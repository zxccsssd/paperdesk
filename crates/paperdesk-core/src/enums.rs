use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Draft,
    Queued,
    Running,
    Stopping,
    Cancelled,
    Completed,
    CompletedWithFailures,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemState {
    Pending,
    ResolvingMetadata,
    SearchingOa,
    DownloadingPdf,
    Deduplicating,
    RetryScheduled,
    SkippedDuplicate,
    CancelRequested,
    Cancelled,
    Completed,
    PartialSuccess,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureStage {
    InputParsing,
    MetadataResolution,
    OaLookup,
    PdfDownload,
    Deduplication,
    StorageMirror,
    Recovery,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureCode {
    InvalidDoi,
    InvalidInputFormat,
    MetadataNotFound,
    MetadataAmbiguous,
    OaNotFound,
    PdfForbidden,
    PdfInvalidContent,
    DownloadInterrupted,
    DuplicateDetected,
    MirrorWriteFailed,
    RecoveryConflict,
    InternalError,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    Metadata,
    OaLocator,
    PdfDownloader,
    Llm,
    HttpTransport,
    ArtifactCache,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RetryBackoffStrategy {
    ExponentialJitter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}
