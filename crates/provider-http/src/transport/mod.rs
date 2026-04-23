use crate::common::decode_base64;
use paperdesk_core::{
    ContractError, FailureCode, FailureStage, HttpRequest, HttpResponse, HttpTransport,
};
use serde_json::Value;
use std::process::Command;

#[derive(Debug, Clone, Copy, Default)]
pub struct ShellHttpTransport;

impl HttpTransport for ShellHttpTransport {
    fn execute(&self, request: HttpRequest) -> Result<HttpResponse, ContractError> {
        #[cfg(target_os = "windows")]
        {
            execute_with_powershell(request)
        }

        #[cfg(not(target_os = "windows"))]
        {
            let _ = request;
            Err(ContractError::new(
                FailureCode::InternalError,
                FailureStage::Unknown,
                "ShellHttpTransport currently supports Windows PowerShell only",
            ))
        }
    }
}

#[cfg(target_os = "windows")]
fn execute_with_powershell(request: HttpRequest) -> Result<HttpResponse, ContractError> {
    let script = build_powershell_script(&request);
    let output = Command::new("powershell")
        .arg("-NoProfile")
        .arg("-NonInteractive")
        .arg("-Command")
        .arg(script)
        .output()
        .map_err(|error| {
            ContractError::new(
                FailureCode::InternalError,
                FailureStage::Unknown,
                format!("failed to start PowerShell transport: {error}"),
            )
        })?;

    if !output.status.success() {
        return Err(ContractError::new(
            FailureCode::InternalError,
            FailureStage::Unknown,
            format!(
                "PowerShell transport failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ),
        ));
    }

    let payload: Value = serde_json::from_slice(&output.stdout).map_err(|error| {
        ContractError::new(
            FailureCode::InternalError,
            FailureStage::Unknown,
            format!("transport returned invalid json: {error}"),
        )
    })?;

    let status = payload
        .get("status")
        .and_then(Value::as_u64)
        .ok_or_else(|| {
            ContractError::new(
                FailureCode::InternalError,
                FailureStage::Unknown,
                "transport payload missing `status`",
            )
        })? as u16;

    let body_base64 = payload
        .get("body_base64")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let body_bytes = decode_base64(body_base64, FailureStage::Unknown)?;

    let mut headers = Vec::new();
    if let Some(header_map) = payload.get("headers").and_then(Value::as_object) {
        for (name, value) in header_map {
            if let Some(text) = value.as_str() {
                headers.push((name.clone(), text.to_string()));
            }
        }
    }

    Ok(HttpResponse {
        status,
        headers,
        body_bytes,
    })
}

#[cfg(target_os = "windows")]
fn build_powershell_script(request: &HttpRequest) -> String {
    let mut header_lines = String::new();
    for (name, value) in &request.headers {
        header_lines.push_str(&format!(
            "$headers['{}']='{}';",
            escape_ps(name),
            escape_ps(value)
        ));
    }

    format!(
        "$ProgressPreference='SilentlyContinue';\
         [Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12;\
         $uri='{}';\
         $method='{}';\
         $headers=@{{}};\
         {}\
         $req=[Net.HttpWebRequest]::Create($uri);\
         $req.Method=$method;\
         foreach($entry in $headers.GetEnumerator()){{\
             if($entry.Key -ieq 'User-Agent'){{$req.UserAgent=$entry.Value;continue}}\
             if($entry.Key -ieq 'Accept'){{$req.Accept=$entry.Value;continue}}\
             $req.Headers[$entry.Key]=$entry.Value\
         }}\
         $resp=$null;\
         try{{$resp=[Net.HttpWebResponse]$req.GetResponse()}}\
         catch [Net.WebException]{{\
             if($_.Exception.Response -ne $null){{$resp=[Net.HttpWebResponse]$_.Exception.Response}}\
             else{{throw}}\
         }}\
         $stream=$resp.GetResponseStream();\
         $ms=New-Object IO.MemoryStream;\
         if($stream -ne $null){{$stream.CopyTo($ms);$stream.Close()}}\
         $outHeaders=@{{}};\
         foreach($key in $resp.Headers.AllKeys){{$outHeaders[$key]=$resp.Headers[$key]}}\
         $outHeaders['x-effective-url']=$resp.ResponseUri.AbsoluteUri;\
         [Console]::Out.Write((ConvertTo-Json @{{status=[int]$resp.StatusCode;headers=$outHeaders;body_base64=[Convert]::ToBase64String($ms.ToArray())}} -Compress -Depth 5));\
         $resp.Close();",
        escape_ps(&request.url),
        escape_ps(&request.method),
        header_lines
    )
}

#[cfg(target_os = "windows")]
fn escape_ps(value: &str) -> String {
    value.replace('\'', "''")
}
