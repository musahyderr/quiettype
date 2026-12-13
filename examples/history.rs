//! Your recent dictations:  cargo run --example history
//! Shows what mello saved in %LOCALAPPDATA%\mello\mello.db (newest first).

use mello::db::{self, repo};
use mello::paths;

fn main() -> anyhow::Result<()> {
    let conn = db::open(&paths::db_path())?;
    let rows = repo::recent_transcripts(&conn, 20)?;
    if rows.is_empty() {
        println!("No dictations saved yet. Run mello and dictate something first.");
    }
    for t in rows {
        println!(
            "#{} {}  {}  spoke {:.1} s, waited {:.1} s, {}",
            t.id,
            t.created_at,
            t.app_name.as_deref().unwrap_or("?"),
            t.duration_ms as f32 / 1000.0,
            t.latency_ms as f32 / 1000.0,
            t.model_id.as_deref().unwrap_or("?"),
        );
        println!("    {}", t.text);
    }
    Ok(())
}
