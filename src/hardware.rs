//! How powerful is this laptop? Used to recommend a speech model that will run well on it,
//! not just the most accurate one.

/// What mello found out about this laptop.
#[derive(Debug, Clone, PartialEq)]
pub struct Laptop {
    /// Threads the processor can run at once (a 6-core Intel i7 with hyper-threading has 12).
    pub cores: usize,
    /// Total memory, in GB.
    pub ram_gb: f32,
    /// AVX2: a set of fast maths instructions that speech models lean on heavily.
    pub avx2: bool,
}

/// A rough grade of how much model this laptop can run comfortably.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Power {
    Low,
    Medium,
    High,
}

impl Laptop {
    pub fn power(&self) -> Power {
        if self.ram_gb < 8.0 || self.cores < 4 || !self.avx2 {
            Power::Low
        } else if self.cores >= 8 && self.ram_gb >= 12.0 {
            Power::High
        } else {
            Power::Medium
        }
    }

    /// e.g. "12 threads, 16 GB memory, fast maths (AVX2): strong"
    pub fn describe(&self) -> String {
        let maths = if self.avx2 { "fast maths (AVX2)" } else { "no fast maths (AVX2)" };
        let grade = match self.power() {
            Power::Low => "light models suit it best",
            Power::Medium => "good",
            Power::High => "strong",
        };
        format!("{} threads, {:.0} GB memory, {maths}: {grade}", self.cores, self.ram_gb)
    }
}

/// Reads this laptop's threads, memory and AVX2 support.
pub fn detect() -> Laptop {
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    Laptop { cores, ram_gb: total_ram_gb(), avx2: has_avx2() }
}

fn has_avx2() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        std::arch::is_x86_feature_detected!("avx2")
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        false
    }
}

fn total_ram_gb() -> f32 {
    #[cfg(windows)]
    {
        use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut status = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        // SAFETY: a plain Win32 call with a correctly sized, initialised struct.
        if unsafe { GlobalMemoryStatusEx(&mut status) }.is_ok() {
            return status.ullTotalPhys as f32 / (1024.0 * 1024.0 * 1024.0);
        }
    }
    0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn laptop(ram_gb: f32, cores: usize, avx2: bool) -> Laptop {
        Laptop { cores, ram_gb, avx2 }
    }

    #[test]
    fn power_levels() {
        assert_eq!(laptop(4.0, 8, true).power(), Power::Low, "little memory");
        assert_eq!(laptop(16.0, 12, true).power(), Power::High);
        assert_eq!(laptop(8.0, 4, true).power(), Power::Medium);
        assert_eq!(laptop(16.0, 12, false).power(), Power::Low, "no fast maths (AVX2)");
        assert_eq!(laptop(16.0, 2, true).power(), Power::Low, "too few threads");
    }

    #[test]
    fn detect_reads_this_machine() {
        let l = detect();
        assert!(l.cores >= 1);
        assert!(l.ram_gb > 0.5, "got {} GB", l.ram_gb);
    }

    #[test]
    fn describes_itself_in_plain_words() {
        let text = laptop(15.6, 12, true).describe();
        assert!(text.contains("12 threads") && text.contains("16 GB"), "{text}");
    }
}
