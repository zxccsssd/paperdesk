use crate::{DedupeDecision, DownloadResult, ResolvedMetadata, TaskItemRecord};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DedupeOutcome {
    pub decision: DedupeDecision,
    pub canonical_pdf_path: Option<String>,
}

#[derive(Debug, Default, Clone)]
pub struct TaskLocalDedupeService {
    canonical_by_doi: HashMap<String, String>,
    canonical_by_sha256: HashMap<String, String>,
    pdf_path_by_canonical_item: HashMap<String, String>,
}

impl TaskLocalDedupeService {
    pub fn decide(
        &mut self,
        item: &TaskItemRecord,
        metadata: &ResolvedMetadata,
        download_result: &DownloadResult,
        canonical_pdf_path: String,
    ) -> DedupeOutcome {
        if let Some(existing_item_id) = self.canonical_by_doi.get(&metadata.doi) {
            return DedupeOutcome {
                canonical_pdf_path: self
                    .pdf_path_by_canonical_item
                    .get(existing_item_id)
                    .cloned(),
                decision: DedupeDecision {
                    is_duplicate: true,
                    canonical_item_id: Some(existing_item_id.clone()),
                    matched_by: Some("doi".to_string()),
                    metadata_merged: false,
                    pdf_reused: true,
                },
            };
        }

        if let Some(existing_item_id) = self.canonical_by_sha256.get(&download_result.sha256) {
            return DedupeOutcome {
                canonical_pdf_path: self
                    .pdf_path_by_canonical_item
                    .get(existing_item_id)
                    .cloned(),
                decision: DedupeDecision {
                    is_duplicate: true,
                    canonical_item_id: Some(existing_item_id.clone()),
                    matched_by: Some("sha256".to_string()),
                    metadata_merged: false,
                    pdf_reused: true,
                },
            };
        }

        self.canonical_by_doi
            .insert(metadata.doi.clone(), item.item_id.clone());
        self.canonical_by_sha256
            .insert(download_result.sha256.clone(), item.item_id.clone());
        self.pdf_path_by_canonical_item
            .insert(item.item_id.clone(), canonical_pdf_path.clone());

        DedupeOutcome {
            canonical_pdf_path: Some(canonical_pdf_path),
            decision: DedupeDecision {
                is_duplicate: false,
                canonical_item_id: Some(item.item_id.clone()),
                matched_by: None,
                metadata_merged: false,
                pdf_reused: false,
            },
        }
    }
}
