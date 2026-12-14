#[tokio::main]
async fn main() -> Result<(), kinetics::error::Error> {
    kinetics::run().await
}
