use paperdesk_core::{HttpRequest, HttpResponse, HttpTransport};
use provider_http::mock::{MockHttpTransport, MockResponse};

#[test]
fn mock_transport_returns_registered_response() {
    let transport = MockHttpTransport::default().with_fixture(
        "GET",
        "https://example.test/paper.pdf",
        MockResponse::Ok(HttpResponse {
            status: 200,
            headers: vec![("content-type".to_string(), "application/pdf".to_string())],
            body_bytes: b"%PDF-1.7 fake".to_vec(),
        }),
    );

    let response = transport
        .execute(HttpRequest {
            method: "GET".to_string(),
            url: "https://example.test/paper.pdf".to_string(),
            headers: Vec::new(),
        })
        .expect("fixture should resolve");

    assert_eq!(response.status, 200);
}
