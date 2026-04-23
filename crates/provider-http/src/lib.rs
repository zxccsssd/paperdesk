pub mod common;
pub mod crossref;
pub mod downloader;
pub mod mock;
pub mod openalex_metadata;
pub mod openalex_oa;
pub mod transport;
pub mod unpaywall;

pub use crossref::CrossrefMetadataProvider;
pub use downloader::HttpPdfDownloader;
pub use openalex_metadata::OpenAlexMetadataProvider;
pub use openalex_oa::OpenAlexOALocator;
pub use transport::ShellHttpTransport;
pub use unpaywall::UnpaywallOALocator;
