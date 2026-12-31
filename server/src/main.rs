//! Thin server binary; all relay logic lives in `nocturne-backend`.

#[tokio::main]
async fn main() {
    nocturne_backend::run().await;
}
