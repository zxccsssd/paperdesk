use crate::{
    ContractError, DownloadFailureDiagnostic, DownloadResult, HealthCheckResult, LlmProviderConfig,
    OACandidate, ProviderAttemptAudit, ResolvedMetadata,
};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetadataQuery {
    pub normalized_doi: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OALocateQuery {
    pub normalized_doi: String,
    pub metadata: ResolvedMetadata,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PdfDownloadQuery {
    pub url: String,
    pub temp_path: String,
    pub timeout_secs: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LlmInvokeRequest {
    pub prompt: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LlmInvokeResponse {
    pub output_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body_bytes: Vec<u8>,
}

pub trait MetadataProvider {
    fn resolve_by_doi(
        &self,
        query: MetadataQuery,
    ) -> Result<(ResolvedMetadata, ProviderAttemptAudit), ContractError>;
}

pub trait OALocatorProvider {
    fn locate(
        &self,
        query: OALocateQuery,
    ) -> Result<(Vec<OACandidate>, ProviderAttemptAudit), ContractError>;
}

pub trait PdfDownloader {
    fn download(
        &self,
        query: PdfDownloadQuery,
    ) -> Result<(DownloadResult, ProviderAttemptAudit), ContractError>;
}

pub trait LlmProvider {
    fn health_check(&self, config: LlmProviderConfig) -> Result<HealthCheckResult, ContractError>;

    fn invoke(&self, request: LlmInvokeRequest) -> Result<LlmInvokeResponse, ContractError>;
}

pub trait HttpTransport {
    fn execute(&self, request: HttpRequest) -> Result<HttpResponse, ContractError>;
}

pub trait ArtifactCache {
    fn lookup_metadata_by_doi(&self, doi: &str) -> Result<Option<ResolvedMetadata>, ContractError>;
    fn lookup_pdf_by_sha_or_doi(
        &self,
        sha256: Option<&str>,
        doi: Option<&str>,
    ) -> Result<Option<String>, ContractError>;
    fn store_metadata_artifact(
        &self,
        doi: &str,
        metadata: &ResolvedMetadata,
    ) -> Result<(), ContractError>;
    fn store_pdf_artifact(
        &self,
        key: &str,
        saved_path: &str,
        metadata: Option<&Value>,
    ) -> Result<(), ContractError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderFailure {
    pub error: ContractError,
    pub audits: Vec<ProviderAttemptAudit>,
    pub download_diagnostic: Option<DownloadFailureDiagnostic>,
}

impl ProviderFailure {
    pub fn new(error: ContractError) -> Self {
        Self {
            error,
            audits: Vec::new(),
            download_diagnostic: None,
        }
    }
}

impl From<ContractError> for ProviderFailure {
    fn from(error: ContractError) -> Self {
        Self::new(error)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetadataResolutionOutcome {
    pub metadata: ResolvedMetadata,
    pub audits: Vec<ProviderAttemptAudit>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OALocateOutcome {
    pub candidates: Vec<OACandidate>,
    pub audits: Vec<ProviderAttemptAudit>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PdfDownloadOutcome {
    pub result: DownloadResult,
    pub audits: Vec<ProviderAttemptAudit>,
    pub staged_pdf_path: Option<String>,
}

pub trait MetadataResolver: Send + Sync {
    fn resolve_metadata(
        &self,
        query: MetadataQuery,
    ) -> Result<MetadataResolutionOutcome, ProviderFailure>;
}

impl<T> MetadataResolver for T
where
    T: MetadataProvider + Send + Sync,
{
    fn resolve_metadata(
        &self,
        query: MetadataQuery,
    ) -> Result<MetadataResolutionOutcome, ProviderFailure> {
        let (metadata, audit) = self.resolve_by_doi(query).map_err(ProviderFailure::from)?;
        Ok(MetadataResolutionOutcome {
            metadata,
            audits: vec![audit],
        })
    }
}

pub trait OALocateService: Send + Sync {
    fn locate_oa(&self, query: OALocateQuery) -> Result<OALocateOutcome, ProviderFailure>;
}

impl<T> OALocateService for T
where
    T: OALocatorProvider + Send + Sync,
{
    fn locate_oa(&self, query: OALocateQuery) -> Result<OALocateOutcome, ProviderFailure> {
        let (candidates, audit) = self.locate(query).map_err(ProviderFailure::from)?;
        Ok(OALocateOutcome {
            candidates,
            audits: vec![audit],
        })
    }
}

pub trait PdfDownloadService: Send + Sync {
    fn download_pdf(&self, query: PdfDownloadQuery) -> Result<PdfDownloadOutcome, ProviderFailure>;
}

impl<T> PdfDownloadService for T
where
    T: PdfDownloader + Send + Sync,
{
    fn download_pdf(&self, query: PdfDownloadQuery) -> Result<PdfDownloadOutcome, ProviderFailure> {
        let (result, audit) = self.download(query).map_err(ProviderFailure::from)?;
        Ok(PdfDownloadOutcome {
            staged_pdf_path: Some(result.saved_path.clone()),
            result,
            audits: vec![audit],
        })
    }
}
