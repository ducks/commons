fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!(
        "{}",
        serde_json::to_string_pretty(&commons_collaboration_api::network::openapi())?
    );
    Ok(())
}
