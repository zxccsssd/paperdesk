use paperdesk_core::{
    ContractError, FailureCode, FailureStage, HttpRequest, HttpResponse, HttpTransport,
};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MockResponse {
    Ok(HttpResponse),
    Err(ContractError),
}

impl MockResponse {
    fn into_result(self) -> Result<HttpResponse, ContractError> {
        match self {
            Self::Ok(response) => Ok(response),
            Self::Err(error) => Err(error),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct MockHttpTransport {
    fixtures: HashMap<String, MockResponse>,
}

impl MockHttpTransport {
    pub fn new(fixtures: impl IntoIterator<Item = (String, MockResponse)>) -> Self {
        Self {
            fixtures: fixtures.into_iter().collect(),
        }
    }

    pub fn with_fixture(mut self, method: &str, url: &str, response: MockResponse) -> Self {
        self.fixtures
            .insert(Self::request_key(method, url), response);
        self
    }

    pub fn request_key(method: &str, url: &str) -> String {
        format!("{} {}", method.trim().to_ascii_uppercase(), url.trim())
    }
}

impl HttpTransport for MockHttpTransport {
    fn execute(&self, request: HttpRequest) -> Result<HttpResponse, ContractError> {
        self.fixtures
            .get(&Self::request_key(&request.method, &request.url))
            .cloned()
            .ok_or_else(|| {
                ContractError::new(
                    FailureCode::InternalError,
                    FailureStage::Unknown,
                    format!(
                        "missing mock transport fixture for {} {}",
                        request.method, request.url
                    ),
                )
            })?
            .into_result()
    }
}
