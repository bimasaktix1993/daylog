use std::fs;
use std::path::PathBuf;

use daylog_server::{integrations_api::build_openapi_spec, router::DaylogOpenApi};
use utoipa::OpenApi;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut spec = DaylogOpenApi::openapi();
    spec.merge(build_openapi_spec());

    let output_path = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("openapi.json"));

    let mut json = serde_json::to_string_pretty(&spec)?;
    json.push('\n');
    fs::write(&output_path, json)?;
    println!("Wrote OpenAPI spec to {}", output_path.display());
    Ok(())
}
