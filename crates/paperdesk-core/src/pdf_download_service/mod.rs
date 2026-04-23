use crate::{
    ContractError, FailureCode, FailureStage, PdfDownloadOutcome, PdfDownloadQuery,
    PdfDownloadService, ProviderFailure,
};
use std::fs;
use std::path::Path;

pub struct ManagedPdfDownloadService<D> {
    inner: D,
}

impl<D> ManagedPdfDownloadService<D> {
    pub fn new(inner: D) -> Self {
        Self { inner }
    }
}

impl<D> PdfDownloadService for ManagedPdfDownloadService<D>
where
    D: PdfDownloadService,
{
    fn download_pdf(&self, query: PdfDownloadQuery) -> Result<PdfDownloadOutcome, ProviderFailure> {
        self.inner.download_pdf(query)
    }
}

pub fn discard_staged_pdf(path: &str) -> Result<(), ContractError> {
    let staged_path = Path::new(path);
    if staged_path.exists() {
        fs::remove_file(staged_path).map_err(|error| {
            ContractError::new(
                FailureCode::MirrorWriteFailed,
                FailureStage::StorageMirror,
                format!("failed to delete staged pdf `{path}`: {error}"),
            )
        })?;
    }
    Ok(())
}
