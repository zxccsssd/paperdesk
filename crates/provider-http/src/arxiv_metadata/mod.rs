use crate::common::{
    build_user_agent, extract_arxiv_id_from_doi, metadata_completeness_score,
    percent_encode_component,
};
use paperdesk_core::{
    ContractError, FailureCode, FailureStage, HttpRequest, HttpTransport, MetadataQuery,
    MetadataResolutionOutcome, MetadataResolver, ProviderFailure, ProviderKind, ProviderProfile,
    ProviderRunContext, ProviderRunError, ProviderRunSuccess, ProviderRunner, ResolvedMetadata,
};
use std::char;
use std::str;

pub struct ArxivMetadataProvider<T> {
    transport: T,
    runner: ProviderRunner,
}

impl<T> ArxivMetadataProvider<T>
where
    T: HttpTransport + Send + Sync,
{
    pub fn new(transport: T, profile: ProviderProfile) -> Self {
        Self {
            transport,
            runner: ProviderRunner::new(profile),
        }
    }
}

impl<T> MetadataResolver for ArxivMetadataProvider<T>
where
    T: HttpTransport + Send + Sync,
{
    fn resolve_metadata(
        &self,
        query: MetadataQuery,
    ) -> Result<MetadataResolutionOutcome, ProviderFailure> {
        let user_agent = build_user_agent(self.runner.profile(), "paperdesk-arxiv");
        let context = ProviderRunContext {
            provider_name: self.runner.profile().provider_name.clone(),
            provider_kind: ProviderKind::Metadata,
            stage: "resolve_metadata".to_string(),
            failure_stage: FailureStage::MetadataResolution,
            request_key: query.normalized_doi.clone(),
            budget_cost: 1,
        };

        let (metadata, audits) = self.runner.execute(context, |attempt_no| {
            let _ = attempt_no;
            let Some(arxiv_id) = extract_arxiv_id_from_doi(&query.normalized_doi) else {
                return Err(ProviderRunError::new(
                    ContractError::new(
                        FailureCode::MetadataNotFound,
                        FailureStage::MetadataResolution,
                        format!(
                            "arxiv metadata provider does not support `{}`",
                            query.normalized_doi
                        ),
                    ),
                    None,
                    "not_found",
                    1,
                ));
            };

            let response = self
                .transport
                .execute(HttpRequest {
                    method: "GET".to_string(),
                    url: build_arxiv_query_url(self.runner.profile().base_url.as_str(), &arxiv_id),
                    headers: vec![
                        ("Accept".to_string(), "application/atom+xml".to_string()),
                        ("User-Agent".to_string(), user_agent.clone()),
                    ],
                })
                .map_err(|error| ProviderRunError::new(error, None, "transport_error", 1))?;

            if response.status == 404 {
                return Err(ProviderRunError::new(
                    ContractError::new(
                        FailureCode::MetadataNotFound,
                        FailureStage::MetadataResolution,
                        format!("arxiv returned 404 for `{}`", query.normalized_doi),
                    ),
                    Some(404),
                    "not_found",
                    1,
                ));
            }
            if response.status >= 400 {
                return Err(ProviderRunError::new(
                    ContractError::new(
                        FailureCode::InternalError,
                        FailureStage::MetadataResolution,
                        format!("arxiv returned HTTP {}", response.status),
                    ),
                    Some(response.status),
                    "http_error",
                    1,
                ));
            }

            let payload = str::from_utf8(&response.body_bytes).map_err(|error| {
                ProviderRunError::new(
                    ContractError::new(
                        FailureCode::InternalError,
                        FailureStage::MetadataResolution,
                        format!("invalid xml payload: {error}"),
                    ),
                    Some(response.status),
                    "parse_error",
                    1,
                )
            })?;
            let metadata = parse_arxiv_metadata(payload, &query.normalized_doi, &arxiv_id)
                .map_err(|error| {
                    ProviderRunError::new(
                        error.clone(),
                        Some(response.status),
                        metadata_result_status(&error),
                        1,
                    )
                })?;

            Ok(ProviderRunSuccess::ok(metadata, Some(response.status), 1))
        })?;

        Ok(MetadataResolutionOutcome { metadata, audits })
    }
}

fn build_arxiv_query_url(base_url: &str, arxiv_id: &str) -> String {
    format!(
        "{base_url}/query?id_list={}",
        percent_encode_component(arxiv_id)
    )
}

fn metadata_result_status(error: &ContractError) -> &'static str {
    match error.code {
        FailureCode::MetadataNotFound => "not_found",
        _ => "parse_error",
    }
}

fn parse_arxiv_metadata(
    payload: &str,
    doi: &str,
    arxiv_id: &str,
) -> Result<ResolvedMetadata, ContractError> {
    let entry = parse_atom_entry(payload)?;
    let title = entry.title.ok_or_else(|| {
        ContractError::new(
            FailureCode::MetadataNotFound,
            FailureStage::MetadataResolution,
            "arxiv metadata missing title",
        )
    })?;
    let authors = entry.authors;
    let first_author = authors.first().cloned();
    let year = entry
        .published
        .as_deref()
        .map(parse_published_year)
        .transpose()?;
    let venue = Some("arXiv".to_string());
    let completeness_score =
        metadata_completeness_score(&title, &authors, year, venue.as_deref(), None);

    Ok(ResolvedMetadata {
        doi: doi.to_string(),
        title,
        authors,
        first_author,
        year,
        venue,
        publisher: None,
        source_provider: "arxiv".to_string(),
        source_confidence: 90,
        completeness_score,
        raw_payload_ref: Some(format!("arxiv://id/{arxiv_id}")),
    })
}

#[derive(Debug, Default)]
struct ParsedArxivEntry {
    title: Option<String>,
    authors: Vec<String>,
    published: Option<String>,
}

fn parse_atom_entry(payload: &str) -> Result<ParsedArxivEntry, ContractError> {
    let Some((entry_body, _)) = extract_tag_body(payload, "entry", 0)? else {
        return Err(ContractError::new(
            FailureCode::MetadataNotFound,
            FailureStage::MetadataResolution,
            "arxiv returned no entry result",
        ));
    };

    let title = extract_first_text(entry_body, "title")?;
    let published = extract_first_text(entry_body, "published")?;
    let mut authors = Vec::new();
    let mut cursor = 0;

    while let Some((author_body, next_cursor)) = extract_tag_body(entry_body, "author", cursor)? {
        if let Some(name) = extract_first_text(author_body, "name")? {
            authors.push(name);
        }
        cursor = next_cursor;
    }

    Ok(ParsedArxivEntry {
        title,
        authors,
        published,
    })
}

fn parse_published_year(published: &str) -> Result<u16, ContractError> {
    let normalized = published.trim();
    let year = normalized.get(0..4).ok_or_else(|| {
        ContractError::new(
            FailureCode::InternalError,
            FailureStage::MetadataResolution,
            format!("arxiv published date `{published}` is missing a four-digit year"),
        )
    })?;
    if !year.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(ContractError::new(
            FailureCode::InternalError,
            FailureStage::MetadataResolution,
            format!("arxiv published date `{published}` has an invalid year prefix"),
        ));
    }

    year.parse::<u16>().map_err(|error| {
        ContractError::new(
            FailureCode::InternalError,
            FailureStage::MetadataResolution,
            format!("failed to parse arxiv published year from `{published}`: {error}"),
        )
    })
}

fn extract_first_text(source: &str, tag: &str) -> Result<Option<String>, ContractError> {
    let Some((body, _)) = extract_tag_body(source, tag, 0)? else {
        return Ok(None);
    };

    decode_xml_text(body).map(Some)
}

fn extract_tag_body<'a>(
    source: &'a str,
    tag: &str,
    from: usize,
) -> Result<Option<(&'a str, usize)>, ContractError> {
    let Some((content_start, after_open)) = find_start_tag(source, tag, from)? else {
        return Ok(None);
    };
    let close_needle = format!("</{tag}>");
    let Some(close_rel) = source[after_open..].find(&close_needle) else {
        return Err(ContractError::new(
            FailureCode::InternalError,
            FailureStage::MetadataResolution,
            format!("invalid arxiv atom payload: unterminated `{tag}` element"),
        ));
    };
    let close_start = after_open + close_rel;
    let after_close = close_start + close_needle.len();

    Ok(Some((&source[content_start..close_start], after_close)))
}

fn find_start_tag(
    source: &str,
    tag: &str,
    from: usize,
) -> Result<Option<(usize, usize)>, ContractError> {
    let open_needle = format!("<{tag}");
    let mut cursor = from;

    while let Some(open_rel) = source[cursor..].find(&open_needle) {
        let open_start = cursor + open_rel;
        let suffix = &source[open_start + open_needle.len()..];
        let after_name = suffix.chars().next();

        if !matches!(
            after_name,
            Some('>') | Some('/') | Some(' ') | Some('\t') | Some('\r') | Some('\n')
        ) {
            cursor = open_start + open_needle.len();
            continue;
        }

        let Some(tag_end_rel) = source[open_start..].find('>') else {
            return Err(ContractError::new(
                FailureCode::InternalError,
                FailureStage::MetadataResolution,
                format!("invalid arxiv atom payload: unterminated `{tag}` start tag"),
            ));
        };
        let tag_end = open_start + tag_end_rel;
        let raw_tag = &source[open_start..=tag_end];
        if raw_tag.trim_end().ends_with("/>") {
            return Err(ContractError::new(
                FailureCode::InternalError,
                FailureStage::MetadataResolution,
                format!("invalid arxiv atom payload: unexpected self-closing `{tag}` element"),
            ));
        }

        return Ok(Some((tag_end + 1, tag_end + 1)));
    }

    Ok(None)
}

fn decode_xml_text(input: &str) -> Result<String, ContractError> {
    let mut decoded = String::with_capacity(input.len());
    let mut cursor = 0;

    while let Some(entity_start_rel) = input[cursor..].find('&') {
        let entity_start = cursor + entity_start_rel;
        decoded.push_str(&input[cursor..entity_start]);

        let Some(entity_end_rel) = input[entity_start..].find(';') else {
            return Err(ContractError::new(
                FailureCode::InternalError,
                FailureStage::MetadataResolution,
                "invalid arxiv atom payload: unterminated XML entity",
            ));
        };
        let entity_end = entity_start + entity_end_rel;
        let entity = &input[entity_start + 1..entity_end];
        decoded.push(resolve_xml_entity(entity)?);
        cursor = entity_end + 1;
    }

    decoded.push_str(&input[cursor..]);
    Ok(collapse_whitespace(&decoded))
}

fn resolve_xml_entity(entity: &str) -> Result<char, ContractError> {
    match entity {
        "amp" => Ok('&'),
        "lt" => Ok('<'),
        "gt" => Ok('>'),
        "quot" => Ok('"'),
        "apos" => Ok('\''),
        _ if entity.starts_with("#x") => decode_numeric_entity(&entity[2..], 16),
        _ if entity.starts_with('#') => decode_numeric_entity(&entity[1..], 10),
        _ => Err(ContractError::new(
            FailureCode::InternalError,
            FailureStage::MetadataResolution,
            format!("invalid arxiv atom payload: unsupported XML entity `&{entity};`"),
        )),
    }
}

fn decode_numeric_entity(raw: &str, radix: u32) -> Result<char, ContractError> {
    let codepoint = u32::from_str_radix(raw, radix).map_err(|error| {
        ContractError::new(
            FailureCode::InternalError,
            FailureStage::MetadataResolution,
            format!("invalid arxiv atom payload: malformed numeric entity `{raw}`: {error}"),
        )
    })?;

    char::from_u32(codepoint).ok_or_else(|| {
        ContractError::new(
            FailureCode::InternalError,
            FailureStage::MetadataResolution,
            format!("invalid arxiv atom payload: unsupported Unicode scalar `{codepoint}`"),
        )
    })
}

fn collapse_whitespace(input: &str) -> String {
    input.split_whitespace().collect::<Vec<_>>().join(" ")
}
