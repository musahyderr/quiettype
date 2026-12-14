//! Cutting long dictation into pieces while you speak.
//!
//! Transcribing 45 seconds only after you let go made you wait over 5 seconds. Instead,
//! whenever you pause naturally, the speech before the pause is sent off as a finished
//! piece and transcribed in the background. When you let go, only the last few seconds
//! are left to do. Cutting inside a pause (never inside a word) keeps every word whole.

/// Judge loudness in 20 ms slices, as audio prep does.
const FRAME_SECS: f32 = 0.020;
/// A pause must last this long to cut there (a gap between words is shorter).
pub const MIN_PAUSE_SECS: f32 = 0.30;
/// A piece is at least this long, so the model always gets some context.
pub const MIN_PIECE_SECS: f32 = 3.0;
/// With no pause at all for this long, cut at the quietest moment anyway.
pub const FORCE_AFTER_SECS: f32 = 20.0;
/// A slice counts as quiet below this many times the room's background noise.
const QUIET_TIMES_FLOOR: f32 = 2.5;

/// Where to cut `mono` (one channel at `rate`), as a sample index, or `None` to wait for
/// a pause. Cuts in the middle of the latest pause that starts at least `MIN_PIECE_SECS` in.
pub fn find_cut(mono: &[f32], rate: u32) -> Option<usize> {
    let frame = ((rate as f32 * FRAME_SECS) as usize).max(1);
    let levels: Vec<f32> = mono.chunks(frame).map(rms).collect();
    if levels.is_empty() {
        return None;
    }
    let mut sorted = levels.clone();
    sorted.sort_by(f32::total_cmp);
    // Quiet means near the room's own noise, and well below your speaking level (so a
    // recording that is nearly all speech doesn't treat soft syllables as pauses).
    let floor = sorted[sorted.len() / 5];
    let speaking = sorted[sorted.len() * 9 / 10];
    let quiet_below = (floor * QUIET_TIMES_FLOOR).min(speaking * 0.15).max(1e-4);

    let min_pause = (MIN_PAUSE_SECS / FRAME_SECS).round() as usize;
    let min_piece = (MIN_PIECE_SECS / FRAME_SECS) as usize;
    let mut best = None;
    let mut run_start = None;
    for (i, &level) in levels.iter().chain(std::iter::once(&f32::MAX)).enumerate() {
        if level < quiet_below {
            run_start.get_or_insert(i);
        } else if let Some(start) = run_start.take()
            && i - start >= min_pause
            && start >= min_piece
        {
            best = Some((start + i) / 2);
        }
    }
    if let Some(mid) = best {
        return Some((mid * frame).min(mono.len()));
    }
    // No pause for a long time: cut at the quietest slice of the last five seconds.
    if mono.len() as f32 >= FORCE_AFTER_SECS * rate as f32 {
        let from = levels.len().saturating_sub((5.0 / FRAME_SECS) as usize);
        let quietest = (from..levels.len()).min_by(|&a, &b| levels[a].total_cmp(&levels[b]))?;
        return Some(quietest * frame);
    }
    None
}

/// Like `find_cut`, but never lets more than about `keep_secs` (plus a second) wait without
/// a cut: with no pause, it cuts at the quietest slice (usually the gap between two words)
/// in the stretch that would leave at most `keep_secs` behind. The pill's preview covers
/// everything not yet in a piece, so this keeps the preview short and quick.
pub fn find_cut_within(mono: &[f32], rate: u32, keep_secs: f32) -> Option<usize> {
    if let Some(cut) = find_cut(mono, rate) {
        return Some(cut);
    }
    if (mono.len() as f32) < (MIN_PIECE_SECS + keep_secs) * rate as f32 {
        return None;
    }
    let frame = ((rate as f32 * FRAME_SECS) as usize).max(1);
    let levels: Vec<f32> = mono.chunks(frame).map(rms).collect();
    let per_sec = (1.0 / FRAME_SECS) as usize;
    let min_piece = (MIN_PIECE_SECS / FRAME_SECS) as usize;
    let from = levels.len().saturating_sub(((keep_secs + 1.0) / FRAME_SECS) as usize).max(min_piece);
    let to = levels.len().saturating_sub(per_sec).max(from + 1).min(levels.len());
    let quietest = (from..to).min_by(|&a, &b| levels[a].total_cmp(&levels[b]))?;
    Some((quietest * frame + frame / 2).min(mono.len()))
}

fn rms(chunk: &[f32]) -> f32 {
    (chunk.iter().map(|s| s * s).sum::<f32>() / chunk.len() as f32).sqrt()
}

/// Joins the text of pieces with single spaces, skipping empty ones.
pub fn join(parts: &[String]) -> String {
    parts.iter().map(|p| p.trim()).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_no_pause_a_cut_comes_before_too_much_is_waiting() {
        // 8 s of unbroken speech: find_cut waits (no pause, under 20 s), find_cut_within
        // cuts so at most about 4 s (+1) is left behind, and never in the first 3 s.
        let mono = speech(&[(8.0, true)]);
        assert_eq!(find_cut(&mono, RATE), None);
        let cut = find_cut_within(&mono, RATE, 4.0).expect("a cut");
        let left = (mono.len() - cut) as f32 / RATE as f32;
        assert!((1.0..=5.1).contains(&left), "left {left} s");
        assert!(cut as f32 / RATE as f32 >= MIN_PIECE_SECS);
        // Short speech is left alone.
        assert_eq!(find_cut_within(&speech(&[(5.0, true)]), RATE, 4.0), None);
    }

    #[test]
    fn a_real_pause_still_wins() {
        let mono = speech(&[(4.0, true), (0.5, false), (4.0, true)]);
        assert_eq!(find_cut_within(&mono, RATE, 4.0), find_cut(&mono, RATE));
    }

    const RATE: u32 = 16_000;

    /// `plan` is a list of (seconds, loud?) stretches: a 200 Hz tone for speech, faint hiss
    /// for pauses.
    fn speech(plan: &[(f32, bool)]) -> Vec<f32> {
        let mut out = Vec::new();
        for &(secs, loud) in plan {
            for i in 0..(secs * RATE as f32) as usize {
                let hiss = 0.002 * ((i * 7919 % 101) as f32 / 50.0 - 1.0);
                let voice = if loud { 0.3 * (i as f32 / RATE as f32 * 200.0 * std::f32::consts::TAU).sin() } else { 0.0 };
                out.push(voice + hiss);
            }
        }
        out
    }

    fn secs(i: usize) -> f32 {
        i as f32 / RATE as f32
    }

    #[test]
    fn cuts_in_the_middle_of_a_pause() {
        let audio = speech(&[(4.0, true), (0.6, false), (2.0, true)]);
        let cut = find_cut(&audio, RATE).expect("a 0.6 s pause after 4 s of speech");
        assert!((4.2..4.4).contains(&secs(cut)), "cut at {}", secs(cut));
    }

    #[test]
    fn a_gap_between_words_is_not_a_pause() {
        let audio = speech(&[(4.0, true), (0.15, false), (2.0, true)]);
        assert_eq!(find_cut(&audio, RATE), None);
    }

    #[test]
    fn too_early_a_pause_is_not_used() {
        // A pause after only 1.5 s would make a tiny piece: wait for a later one.
        let audio = speech(&[(1.5, true), (0.6, false), (2.0, true)]);
        assert_eq!(find_cut(&audio, RATE), None);
    }

    #[test]
    fn the_latest_pause_wins() {
        let audio = speech(&[(3.5, true), (0.5, false), (3.0, true), (0.5, false), (1.0, true)]);
        let cut = find_cut(&audio, RATE).unwrap();
        assert!((7.1..7.4).contains(&secs(cut)), "cut at {}", secs(cut));
    }

    #[test]
    fn a_pause_still_going_on_counts() {
        // You've stopped talking for a moment right now: cut there.
        let audio = speech(&[(5.0, true), (0.8, false)]);
        let cut = find_cut(&audio, RATE).unwrap();
        assert!((5.2..5.6).contains(&secs(cut)), "cut at {}", secs(cut));
    }

    #[test]
    fn talking_without_any_pause_is_cut_after_a_while() {
        assert_eq!(find_cut(&speech(&[(12.0, true)]), RATE), None);
        let cut = find_cut(&speech(&[(21.0, true)]), RATE).expect("forced cut after 20 s");
        assert!(secs(cut) >= 16.0, "cut late, at {}", secs(cut));
    }

    #[test]
    fn pieces_join_with_single_spaces() {
        let parts = vec!["Hello there.".to_string(), "".into(), " How are you? ".into()];
        assert_eq!(join(&parts), "Hello there. How are you?");
        assert_eq!(join(&[]), "");
    }
}
