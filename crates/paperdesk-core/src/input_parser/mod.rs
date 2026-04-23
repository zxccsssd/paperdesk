use crate::{ContractError, CreateTaskPayload, FailureCode, FailureStage};

pub const INPUT_SOURCE_MULTILINE_TEXT: &str = "multiline_text";
pub const INPUT_SOURCE_TXT: &str = "txt";
pub const INPUT_SOURCE_CSV: &str = "csv";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedTaskInput {
    pub items: Vec<ParsedInputItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedInputItem {
    pub raw_input: String,
    pub normalized_doi: String,
    pub source_row_index: u32,
}

#[derive(Debug, Clone, Default)]
pub struct InputParser;

impl InputParser {
    pub fn parse(&self, payload: &CreateTaskPayload) -> Result<ParsedTaskInput, ContractError> {
        let source = payload.input_source_type.trim().to_ascii_lowercase();
        let items = match source.as_str() {
            INPUT_SOURCE_MULTILINE_TEXT | INPUT_SOURCE_TXT => {
                parse_text_lines(&payload.raw_input_lines)?
            }
            INPUT_SOURCE_CSV => parse_csv_lines(&payload.raw_input_lines)?,
            other => {
                return Err(ContractError::new(
                    FailureCode::InvalidInputFormat,
                    FailureStage::InputParsing,
                    format!("unsupported input_source_type `{other}`"),
                ))
            }
        };

        if items.is_empty() {
            return Err(ContractError::new(
                FailureCode::InvalidInputFormat,
                FailureStage::InputParsing,
                "no valid DOI rows found in input payload",
            ));
        }

        Ok(ParsedTaskInput { items })
    }
}

pub fn normalize_doi(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    let lowered = trimmed
        .trim_matches(|c: char| matches!(c, '"' | '\'' | '`'))
        .to_ascii_lowercase();

    let mut candidate = lowered.as_str();
    for prefix in [
        "https://doi.org/",
        "http://doi.org/",
        "https://dx.doi.org/",
        "http://dx.doi.org/",
        "doi:",
    ] {
        if let Some(stripped) = candidate.strip_prefix(prefix) {
            candidate = stripped;
            break;
        }
    }

    if let Some(index) = candidate.find("10.") {
        candidate = &candidate[index..];
    }

    let token = candidate
        .split_whitespace()
        .next()
        .unwrap_or(candidate)
        .trim_end_matches(|c: char| {
            matches!(
                c,
                '.' | ',' | ';' | ':' | ')' | ']' | '}' | '>' | '"' | '\''
            )
        });

    if token.starts_with("10.") && token.contains('/') {
        Some(token.to_string())
    } else {
        None
    }
}

fn parse_text_lines(lines: &[String]) -> Result<Vec<ParsedInputItem>, ContractError> {
    let mut items = Vec::new();
    for (index, raw_line) in lines.iter().enumerate() {
        let raw_input = raw_line.trim();
        if raw_input.is_empty() {
            continue;
        }

        let normalized_doi = normalize_doi(raw_input).ok_or_else(|| {
            ContractError::new(
                FailureCode::InvalidDoi,
                FailureStage::InputParsing,
                format!("invalid DOI at line {}", index + 1),
            )
        })?;

        items.push(ParsedInputItem {
            raw_input: raw_input.to_string(),
            normalized_doi,
            source_row_index: index as u32 + 1,
        });
    }

    Ok(items)
}

fn parse_csv_lines(lines: &[String]) -> Result<Vec<ParsedInputItem>, ContractError> {
    if lines.is_empty() {
        return Ok(Vec::new());
    }

    let header = parse_csv_record(&lines[0]);
    let doi_index = header
        .iter()
        .position(|column| sanitize_header(column) == "doi")
        .ok_or_else(|| {
            ContractError::new(
                FailureCode::InvalidInputFormat,
                FailureStage::InputParsing,
                "CSV input must include a `doi` column",
            )
        })?;

    let mut items = Vec::new();
    for (line_index, line) in lines.iter().enumerate().skip(1) {
        if line.trim().is_empty() {
            continue;
        }

        let fields = parse_csv_record(line);
        let raw_input = fields
            .get(doi_index)
            .map(|value| value.trim())
            .unwrap_or_default();
        if raw_input.is_empty() {
            continue;
        }

        let normalized_doi = normalize_doi(raw_input).ok_or_else(|| {
            ContractError::new(
                FailureCode::InvalidDoi,
                FailureStage::InputParsing,
                format!("invalid DOI in CSV row {}", line_index + 1),
            )
        })?;

        items.push(ParsedInputItem {
            raw_input: raw_input.to_string(),
            normalized_doi,
            source_row_index: line_index as u32,
        });
    }

    Ok(items)
}

fn parse_csv_record(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut chars = line.chars().peekable();
    let mut in_quotes = false;

    while let Some(ch) = chars.next() {
        match ch {
            '"' => {
                if in_quotes && matches!(chars.peek(), Some('"')) {
                    current.push('"');
                    chars.next();
                } else {
                    in_quotes = !in_quotes;
                }
            }
            ',' if !in_quotes => {
                fields.push(current.trim().to_string());
                current.clear();
            }
            _ => current.push(ch),
        }
    }

    fields.push(current.trim().to_string());
    fields
}

fn sanitize_header(column: &str) -> String {
    column
        .trim()
        .trim_start_matches('\u{feff}')
        .to_ascii_lowercase()
}
