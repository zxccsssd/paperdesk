use paperdesk_core::{ContractError, FailureCode, FailureStage, HttpResponse, ProviderProfile};
use serde_json::Value;

pub fn build_user_agent(profile: &ProviderProfile, product: &str) -> String {
    let base = profile
        .user_agent_suffix
        .clone()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| product.to_string());

    match profile.contact_email.as_deref() {
        Some(email) if !email.trim().is_empty() => format!("{base} (mailto:{})", email.trim()),
        _ => base,
    }
}

pub fn header_value(response: &HttpResponse, name: &str) -> Option<String> {
    response
        .headers
        .iter()
        .find(|(header, _)| header.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.clone())
}

pub fn effective_url(response: &HttpResponse, fallback: &str) -> String {
    header_value(response, "x-effective-url").unwrap_or_else(|| fallback.to_string())
}

pub fn json_body(response: &HttpResponse, stage: FailureStage) -> Result<Value, ContractError> {
    serde_json::from_slice::<Value>(&response.body_bytes).map_err(|error| {
        ContractError::new(
            FailureCode::InternalError,
            stage,
            format!("invalid json payload: {error}"),
        )
    })
}

pub fn percent_encode_component(input: &str) -> String {
    let mut encoded = String::with_capacity(input.len());
    for byte in input.bytes() {
        let unreserved = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~');
        if unreserved {
            encoded.push(char::from(byte));
        } else {
            encoded.push('%');
            encoded.push(hex_digit(byte >> 4));
            encoded.push(hex_digit(byte & 0x0f));
        }
    }
    encoded
}

pub fn host_from_url(url: &str) -> String {
    let without_scheme = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
    without_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .to_string()
}

pub fn first_string(value: &Value) -> Option<String> {
    match value {
        Value::String(text) if !text.trim().is_empty() => Some(text.trim().to_string()),
        Value::Array(values) => values.iter().find_map(first_string),
        _ => None,
    }
}

pub fn joined_author_name(value: &Value) -> Option<String> {
    let family = value
        .get("family")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default();
    let given = value
        .get("given")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default();
    let literal = value
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default();

    if !literal.is_empty() {
        Some(literal.to_string())
    } else if !family.is_empty() && !given.is_empty() {
        Some(format!("{given} {family}"))
    } else if !family.is_empty() {
        Some(family.to_string())
    } else if !given.is_empty() {
        Some(given.to_string())
    } else {
        None
    }
}

pub fn metadata_completeness_score(
    title: &str,
    authors: &[String],
    year: Option<u16>,
    venue: Option<&str>,
    publisher: Option<&str>,
) -> u8 {
    let mut score = 0_u8;
    if !title.trim().is_empty() {
        score = score.saturating_add(30);
    }
    if !authors.is_empty() {
        score = score.saturating_add(25);
    }
    if year.is_some() {
        score = score.saturating_add(15);
    }
    if venue.is_some() {
        score = score.saturating_add(15);
    }
    if publisher.is_some() {
        score = score.saturating_add(15);
    }
    score
}

pub fn is_supported_arxiv_doi(normalized_doi: &str) -> bool {
    extract_arxiv_id_from_doi(normalized_doi).is_some()
}

pub fn extract_arxiv_id_from_doi(normalized_doi: &str) -> Option<String> {
    const ARXIV_DOI_PREFIX: &str = "10.48550/arxiv.";

    let arxiv_id = normalized_doi.strip_prefix(ARXIV_DOI_PREFIX)?;
    if is_supported_arxiv_id(arxiv_id) {
        Some(arxiv_id.to_string())
    } else {
        None
    }
}

fn is_supported_arxiv_id(arxiv_id: &str) -> bool {
    let Some((year_month, sequence_and_version)) = arxiv_id.split_once('.') else {
        return false;
    };
    if year_month.len() != 4 || !year_month.bytes().all(|byte| byte.is_ascii_digit()) {
        return false;
    }

    let (sequence, version) = match sequence_and_version.split_once('v') {
        Some((sequence, version)) => (sequence, Some(version)),
        None => (sequence_and_version, None),
    };

    if !(sequence.len() == 4 || sequence.len() == 5)
        || !sequence.bytes().all(|byte| byte.is_ascii_digit())
    {
        return false;
    }

    match version {
        Some(version) => !version.is_empty() && version.bytes().all(|byte| byte.is_ascii_digit()),
        None => true,
    }
}

pub fn decode_base64(input: &str, stage: FailureStage) -> Result<Vec<u8>, ContractError> {
    let mut output = Vec::with_capacity(input.len() * 3 / 4);
    let mut quartet = [0_u8; 4];
    let mut quartet_len = 0_usize;

    for byte in input.bytes().filter(|byte| !byte.is_ascii_whitespace()) {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => 64,
            _ => {
                return Err(ContractError::new(
                    FailureCode::InternalError,
                    stage,
                    format!("invalid base64 byte `{byte}`"),
                ))
            }
        };

        quartet[quartet_len] = value;
        quartet_len += 1;

        if quartet_len == 4 {
            decode_quartet(&quartet, &mut output, stage)?;
            quartet_len = 0;
        }
    }

    if quartet_len != 0 {
        return Err(ContractError::new(
            FailureCode::InternalError,
            stage,
            "truncated base64 payload",
        ));
    }

    Ok(output)
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = sha256(bytes);
    let mut output = String::with_capacity(64);
    for byte in digest {
        output.push(hex_digit(byte >> 4));
        output.push(hex_digit(byte & 0x0f));
    }
    output
}

fn decode_quartet(
    quartet: &[u8; 4],
    output: &mut Vec<u8>,
    stage: FailureStage,
) -> Result<(), ContractError> {
    let padding = quartet.iter().filter(|value| **value == 64).count();
    if padding > 2 || (padding > 0 && quartet[2] == 64 && quartet[3] != 64) {
        return Err(ContractError::new(
            FailureCode::InternalError,
            stage,
            "invalid base64 padding",
        ));
    }

    let a = if quartet[0] == 64 { 0 } else { quartet[0] };
    let b = if quartet[1] == 64 { 0 } else { quartet[1] };
    let c = if quartet[2] == 64 { 0 } else { quartet[2] };
    let d = if quartet[3] == 64 { 0 } else { quartet[3] };

    output.push((a << 2) | (b >> 4));
    if quartet[2] != 64 {
        output.push((b << 4) | (c >> 2));
    }
    if quartet[3] != 64 {
        output.push((c << 6) | d);
    }
    Ok(())
}

fn sha256(bytes: &[u8]) -> [u8; 32] {
    const H0: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    let mut message = bytes.to_vec();
    let bit_len = (message.len() as u64) * 8;
    message.push(0x80);
    while (message.len() % 64) != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_len.to_be_bytes());

    let mut state = H0;
    let mut schedule = [0_u32; 64];

    for chunk in message.chunks_exact(64) {
        for (index, word) in chunk.chunks_exact(4).enumerate().take(16) {
            schedule[index] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for index in 16..64 {
            let s0 = schedule[index - 15].rotate_right(7)
                ^ schedule[index - 15].rotate_right(18)
                ^ (schedule[index - 15] >> 3);
            let s1 = schedule[index - 2].rotate_right(17)
                ^ schedule[index - 2].rotate_right(19)
                ^ (schedule[index - 2] >> 10);
            schedule[index] = schedule[index - 16]
                .wrapping_add(s0)
                .wrapping_add(schedule[index - 7])
                .wrapping_add(s1);
        }

        let mut a = state[0];
        let mut b = state[1];
        let mut c = state[2];
        let mut d = state[3];
        let mut e = state[4];
        let mut f = state[5];
        let mut g = state[6];
        let mut h = state[7];

        for index in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[index])
                .wrapping_add(schedule[index]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }

    let mut digest = [0_u8; 32];
    for (index, word) in state.iter().enumerate() {
        digest[index * 4..index * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    digest
}

fn hex_digit(value: u8) -> char {
    match value {
        0..=9 => char::from(b'0' + value),
        _ => char::from(b'A' + (value - 10)),
    }
}
