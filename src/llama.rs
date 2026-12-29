//! Runs llama.cpp's own program, `llama-server`, as a hidden helper of Quiet Type. Cohere
//! Transcribe needs it: neither whisper.cpp nor sherpa-onnx can run that model.
//!
//! A separate program rather than a library, because whisper.cpp already carries its own copy
//! of the same maths code (ggml), and two versions of it can't live in one program.
//!
//! What keeps it private and tidy:
//! - it listens on 127.0.0.1 only (this computer), on a port picked at random each time;
//! - it answers only requests carrying a password made up for that one run, so a web page or
//!   another app can't use it;
//! - it is started with `--offline`, and requests to it never go through a proxy;
//! - its output is thrown away: it could contain your words;
//! - it closes when Quiet Type ends, even if Quiet Type crashes (Windows: a "job object"; a Mac
//!   and Linux: `KEEPER`).
//!
//! The helpers rest: after five quiet minutes they stop, which gives the graphics card its
//! memory back and lets it sleep, on battery and on the charger. They start again when you press the talk key (see `wake`).

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use anyhow::Context;

/// Reading a 2 GB model from a slow disk takes a while.
const START_LIMIT: Duration = Duration::from_secs(120);
const ANSWER_LIMIT: Duration = Duration::from_secs(120);

/// The helper program, if this copy of Quiet Type came with it: `engine\llama-server.exe`
/// (no `.exe` on a Mac or Linux) beside Quiet Type, or in the build folder, for tests and the
/// developer tools (see `paths::build_folder`).
pub fn program() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    if !new_enough() {
        return None;
    }
    let beside = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf));
    [beside, crate::paths::build_folder()]
        .into_iter()
        .flatten()
        .map(|dir| dir.join("engine").join(if cfg!(windows) { "llama-server.exe" } else { "llama-server" }))
        .find(|p| p.is_file())
}

/// The helper is built for macOS 13.3 and newer; Quiet Type itself also runs on 11 and 12.
#[cfg(target_os = "macos")]
fn new_enough() -> bool {
    static NEW: LazyLock<bool> = LazyLock::new(|| {
        let said = Command::new("/usr/bin/sw_vers").arg("-productVersion").stdin(Stdio::null()).output();
        said.is_ok_and(|o| at_least_13_3(&String::from_utf8_lossy(&o.stdout)))
    });
    *NEW
}

#[cfg(any(target_os = "macos", test))]
fn at_least_13_3(version: &str) -> bool {
    let mut parts = version.trim().split('.').map(|n| n.parse::<u32>().unwrap_or(0));
    (parts.next().unwrap_or(0), parts.next().unwrap_or(0)) >= (13, 3)
}

const LIST_LIMIT: Duration = Duration::from_secs(40);

/// The graphics cards the helper can use: name and memory in MB. Empty if it finds none.
pub fn cards() -> Vec<(String, u64)> {
    let Some(program) = program() else { return Vec::new() };
    let mut command = Command::new(&program);
    command.arg("--list-devices").stdin(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // no window
    let Ok(mut child) = command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() else { return Vec::new() };
    // A graphics driver that hangs must not leave the helper behind.
    let started = Instant::now();
    while matches!(child.try_wait(), Ok(None)) {
        if started.elapsed() > LIST_LIMIT {
            let _ = child.kill();
            let _ = child.wait();
            return Vec::new();
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let Ok(out) = child.wait_with_output() else { return Vec::new() };
    cards_in(&format!("{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

/// Reads lines like "  Vulkan1: NVIDIA GeForce RTX 3050 (6002 MiB, 5234 MiB free)".
fn cards_in(list: &str) -> Vec<(String, u64)> {
    list.lines()
        .filter_map(|l| {
            let (about, memory) = l.trim().rsplit_once(" (")?;
            let (_, name) = about.split_once(": ")?;
            // Not a card: the processor pretending to be one.
            let pretend = ["llvmpipe", "lavapipe", "swiftshader", "basic render"].iter().any(|p| name.to_lowercase().contains(p));
            (!pretend).then_some((name.to_string(), memory.split_once(" MiB,")?.0.parse().ok()?))
        })
        .collect()
}

/// A helper and how to start it. Dropping it stops the program and gives its memory back.
pub struct Server {
    engine: Arc<Engine>,
}

struct Engine {
    args: Vec<std::ffi::OsString>,
    agent: ureq::Agent,
    /// None while it rests. Shared with the requests being answered, so a helper that was
    /// replaced ends only after its last answer.
    running: Mutex<Option<Arc<Running>>>,
    stand_in: Option<StandIn>,
    /// The real helper is starting behind the stand-in.
    replacing: AtomicBool,
}

/// A graphics card takes 3 to 8 seconds to start again, the processor 1 to 2. So after a rest
/// the processor answers first, until the card is ready to take over.
pub struct StandIn {
    /// How to start the helper on the processor.
    pub args: Vec<std::ffi::OsString>,
    /// A request (path, JSON) that gets the card going, so your words aren't its slow first ones.
    pub warm_up: (&'static str, Vec<u8>),
}

/// The program itself, while it runs.
struct Running {
    child: Mutex<Child>,
    stand_in: bool,
    port: u16,
    password: String,
    #[cfg(windows)]
    _job: job::Job,
}

/// How long nothing must have been said before the helpers rest.
const REST_AFTER: Duration = Duration::from_secs(5 * 60);
/// The same with the charger in. Starting again made the first dictation wait 5 seconds, and
/// a helper that only waits costs a plugged-in laptop next to nothing (card at 0%, 7 W).
const REST_AFTER_PLUGGED_IN: Duration = Duration::from_secs(30 * 60);

/// Is the charger in? "No" where we can't tell, so a battery is never drained by mistake.
fn plugged_in() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
        let mut now = SYSTEM_POWER_STATUS::default();
        // SAFETY: Windows fills in the struct it is given; 1 means mains power.
        unsafe { GetSystemPowerStatus(&mut now) }.is_ok() && now.ACLineStatus == 1
    }
    // The first line says: Now drawing from 'AC Power' (or 'Battery Power').
    #[cfg(target_os = "macos")]
    {
        let said = Command::new("/usr/bin/pmset").args(["-g", "batt"]).stdin(Stdio::null()).output();
        said.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("'AC Power'"))
    }
    #[cfg(target_os = "linux")]
    mains_in(Path::new("/sys/class/power_supply"))
}

/// Linux lists every charger and battery in a folder. A PC without a battery is always plugged in.
#[cfg(target_os = "linux")]
fn mains_in(supplies: &Path) -> bool {
    let read = |dir: &Path, name: &str| std::fs::read_to_string(dir.join(name)).unwrap_or_default().trim().to_string();
    let Ok(list) = std::fs::read_dir(supplies) else { return false }; // can't tell
    // A wireless mouse's battery (or its charger) says "Device"; it isn't the computer's.
    let all: Vec<PathBuf> = list.flatten().map(|e| e.path()).filter(|d| read(d, "scope") != "Device").collect();
    let battery = all.iter().any(|d| read(d, "type") == "Battery");
    !battery || all.iter().any(|d| read(d, "type") != "Battery" && read(d, "online") == "1")
}

/// Every helper there is, when one was last needed, and how many requests are being answered.
static ENGINES: Mutex<Vec<Weak<Engine>>> = Mutex::new(Vec::new());
static NEEDED: LazyLock<Mutex<Instant>> = LazyLock::new(|| Mutex::new(Instant::now()));
static BUSY: AtomicUsize = AtomicUsize::new(0);
static RESTING: AtomicBool = AtomicBool::new(false);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn engines() -> Vec<Arc<Engine>> {
    let mut all = lock(&ENGINES);
    all.retain(|e| e.strong_count() > 0);
    all.iter().filter_map(Weak::upgrade).collect()
}

/// You pressed the talk key: helpers that rest start again while you speak. Never waits.
pub fn wake() {
    *lock(&NEEDED) = Instant::now();
    if !RESTING.swap(false, Ordering::SeqCst) {
        return;
    }
    for engine in engines() {
        std::thread::spawn(move || {
            if let Err(e) = Engine::awake(&engine) {
                eprintln!("  the voice's engine didn't start again: {e:#}"); // the next request tries once more
            }
        });
    }
}

/// Stops every helper if none was needed for `after`. Returns how many it stopped.
pub(crate) fn rest(after: Duration) -> usize {
    let mut stopped = 0;
    for engine in engines() {
        // One that is starting right now is needed: leave it.
        let Ok(mut running) = engine.running.try_lock() else { continue };
        if running.is_some() && BUSY.load(Ordering::SeqCst) == 0 && lock(&NEEDED).elapsed() >= after {
            RESTING.store(true, Ordering::SeqCst);
            *running = None;
            stopped += 1;
        }
    }
    stopped
}

/// Looks every now and then whether the helpers can rest. MELLO_REST_SECS (for testing) rests
/// them after that many seconds.
fn rest_when_quiet() {
    static WATCH: std::sync::Once = std::sync::Once::new();
    WATCH.call_once(|| {
        let test: Option<Duration> = std::env::var("MELLO_REST_SECS").ok().and_then(|s| s.parse().ok()).map(Duration::from_secs);
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(if test.is_some() { Duration::from_secs(1) } else { Duration::from_secs(20) });
                let stopped = rest(test.unwrap_or(if plugged_in() { REST_AFTER_PLUGGED_IN } else { REST_AFTER }));
                if stopped > 0 {
                    println!("  resting: {stopped} engine(s) stopped until you press the key");
                }
            }
        });
    });
}

/// Counts one request being answered, so the helper never rests in the middle of it.
struct Answering {
    by: Arc<Running>,
}

impl Drop for Answering {
    fn drop(&mut self) {
        *lock(&NEEDED) = Instant::now();
        BUSY.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Engine {
    /// Makes sure the helper runs, and keeps it running for one request.
    fn awake(self: &Arc<Self>) -> anyhow::Result<Answering> {
        let mut running = lock(&self.running);
        // It died (a graphics driver restart, say): start it again now, not after a failed request.
        if running.as_ref().is_some_and(|r| !r.alive()) {
            *running = None;
        }
        if running.is_none() {
            let started = Instant::now();
            let quick = self.stand_in.as_ref().and_then(|s| {
                Running::start(&s.args, &self.agent, true).inspect_err(|e| eprintln!("  the processor couldn't stand in: {e:#}")).ok()
            });
            let on = if quick.is_some() { " on the processor" } else { "" };
            *running = Some(Arc::new(match quick {
                Some(quick) => quick,
                None => Running::start(&self.args, &self.agent, false)?,
            }));
            println!("  an engine is awake again{on} after {} ms", started.elapsed().as_millis());
            if !on.is_empty() {
                self.replace_stand_in();
            }
        }
        BUSY.fetch_add(1, Ordering::SeqCst); // while `running` is locked, so `rest` can't miss it
        let now = running.as_ref().context("the voice's engine isn't running")?;
        Ok(Answering { by: now.clone() })
    }

    /// Starts the real helper in the background and lets it take over from the stand-in.
    fn replace_stand_in(self: &Arc<Self>) {
        if self.replacing.swap(true, Ordering::SeqCst) {
            return;
        }
        let engine = self.clone();
        std::thread::spawn(move || {
            let started = Instant::now();
            let real = Running::start(&engine.args, &engine.agent, false).and_then(|real| {
                if let Some(s) = &engine.stand_in {
                    let answer = real.ask(&engine.agent, s.warm_up.0, "application/json", &s.warm_up.1)?;
                    anyhow::ensure!(answer.status().is_success(), "it refused its first request ({})", answer.status());
                }
                Ok(real)
            });
            // Only in the stand-in's place: if everything went to rest meanwhile, so does this.
            let mut running = lock(&engine.running);
            engine.replacing.store(false, Ordering::SeqCst);
            match real {
                Ok(real) if running.as_ref().is_some_and(|r| r.stand_in) => {
                    *running = Some(Arc::new(real));
                    println!("  the graphics card took over after {} ms", started.elapsed().as_millis());
                }
                Ok(_) => {}
                Err(e) => eprintln!("  staying on the processor, the graphics card didn't start: {e:#}"),
            }
        });
    }
}

impl Server {
    /// Starts the helper with `args` (the model and how to run it) and waits until it's ready.
    pub fn start(args: &[std::ffi::OsString]) -> anyhow::Result<Server> {
        Self::start_with(args, None)
    }

    /// The same, with a stand-in for when it has rested.
    pub fn start_with(args: &[std::ffi::OsString], stand_in: Option<StandIn>) -> anyhow::Result<Server> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .proxy(None) // your voice goes straight to the helper, never through a proxy
            .http_status_as_error(false) // so the helper's own explanation can be read
            .timeout_global(Some(ANSWER_LIMIT))
            .build()
            .into();
        let running = Mutex::new(Some(Arc::new(Running::start(args, &agent, false)?)));
        let engine = Arc::new(Engine { args: args.to_vec(), agent, running, stand_in, replacing: AtomicBool::new(false) });
        *lock(&NEEDED) = Instant::now();
        lock(&ENGINES).push(Arc::downgrade(&engine));
        rest_when_quiet();
        Ok(Server { engine })
    }

    /// Is the helper still running? (A resting one counts: it starts again when it's needed.)
    pub fn alive(&mut self) -> bool {
        lock(&self.engine.running).as_ref().is_none_or(|r| r.alive())
    }

    /// Ends the program the way a crash would.
    #[cfg(test)]
    pub(crate) fn crash(&self) {
        if let Some(r) = lock(&self.engine.running).as_ref() {
            let mut child = lock(&r.child);
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    /// Sends a request and returns the answer as JSON.
    pub fn post(&self, path: &str, content_type: &str, body: &[u8]) -> anyhow::Result<serde_json::Value> {
        let answering = self.engine.awake()?;
        let mut answer = answering.by.ask(&self.engine.agent, path, content_type, body)?;
        let ok = answer.status().is_success();
        let text = answer.body_mut().read_to_string().context("The voice's engine sent a broken answer")?;
        let json: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
        anyhow::ensure!(ok, "the voice's engine refused: {}", json["error"]["message"].as_str().unwrap_or("no reason given"));
        Ok(json)
    }

    /// Sends a chat request and hands over the answer as it is written. `more` gets each bit of
    /// text and says whether to go on; if not, the helper stops writing too. Returns why the
    /// answer ended ("stop" is a finished one), or None if `more` ended it.
    pub fn post_stream(&self, path: &str, body: &[u8], more: &mut dyn FnMut(&str) -> bool) -> anyhow::Result<Option<String>> {
        use std::io::BufRead;
        let answering = self.engine.awake()?;
        let mut answer = answering.by.ask(&self.engine.agent, path, "application/json", body)?;
        anyhow::ensure!(answer.status().is_success(), "the engine refused ({})", answer.status());
        for line in std::io::BufReader::new(answer.body_mut().as_reader()).lines() {
            let line = line.context("The engine stopped halfway")?;
            let Some(data) = line.strip_prefix("data: ") else { continue };
            let bit: serde_json::Value = serde_json::from_str(data).context("The engine sent something unreadable")?;
            anyhow::ensure!(bit["error"].is_null(), "the engine stopped: {}", bit["error"]["message"].as_str().unwrap_or("no reason given"));
            let choice = &bit["choices"][0];
            if !more(choice["delta"]["content"].as_str().unwrap_or_default()) {
                return Ok(None); // the connection closes here, which is what stops the helper
            }
            if let Some(why) = choice["finish_reason"].as_str() {
                return Ok(Some(why.to_string()));
            }
        }
        anyhow::bail!("the engine's answer had no end")
    }

    #[cfg(test)]
    pub fn address_and_process(&self) -> (String, u32) {
        let running = lock(&self.engine.running);
        let now = running.as_ref().unwrap();
        (now.address(), lock(&now.child).id())
    }

    #[cfg(test)]
    pub(crate) fn on_stand_in(&self) -> bool {
        lock(&self.engine.running).as_ref().is_some_and(|r| r.stand_in)
    }
}

/// A Mac and Linux have no "job object", so a tiny shell script keeps the helper instead. It
/// holds one end of a pipe and Quiet Type the other. However Quiet Type ends, the system closes
/// its end; `read` then returns and the helper is stopped. If the helper ends first, so does
/// the script.
#[cfg(unix)]
const KEEPER: &str = r#"exec 3<&0
"$0" "$@" 3<&- </dev/null &
helper=$!
{ read -r _ <&3; kill -9 "$helper"; } &
watch=$!
wait "$helper"
how=$?
kill "$watch"
exit "$how""#;

/// The command that runs `program`; its arguments are added after this.
fn kept(program: &Path) -> Command {
    #[cfg(unix)]
    {
        let mut command = Command::new("/bin/sh");
        command.arg("-c").arg(KEEPER).arg(program).stdin(Stdio::piped());
        command
    }
    #[cfg(not(unix))]
    {
        let mut command = Command::new(program);
        command.stdin(Stdio::null());
        command
    }
}

impl Running {
    fn start(args: &[std::ffi::OsString], agent: &ureq::Agent, stand_in: bool) -> anyhow::Result<Running> {
        let program = program().context("this copy of Quiet Type doesn't include the engine for this voice")?;
        let port = free_port()?;
        let password = random_password()?;
        let mut command = kept(&program);
        // Settings left in the environment for someone's own llama.cpp must not change ours.
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().to_ascii_uppercase().starts_with("LLAMA_") {
                command.env_remove(&name);
            }
        }
        command
            .args(args)
            .args(["--host", "127.0.0.1", "--port", &port.to_string()])
            .args(["--offline", "--no-ui", "--no-slots", "--parallel", "1", "--cache-ram", "0"])
            // Web pages in your browser may not read its answers, not even "I'm running".
            .args(["--cors-origins", "localhost"])
            // In the environment, not on the command line, which other programs can read.
            .env("LLAMA_API_KEY", &password)
            .current_dir(program.parent().context("the engine has no folder")?)
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // Told not to use a graphics card, the helper still opens every card's driver, which keeps
        // a laptop's card awake (16 watts) for nothing. Hide the drivers from it.
        if args.windows(2).any(|a| a[0] == "--device" && a[1] == "none") {
            command.env("VK_LOADER_DRIVERS_DISABLE", "*");
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        #[cfg(windows)]
        let job = job::Job::new()?;
        #[allow(unused_mut)]
        let mut child = command.spawn().with_context(|| format!("Couldn't start {}", program.display()))?;
        #[cfg(windows)]
        if let Err(e) = job.add(&child) {
            // Never leave a helper running that wouldn't close with Quiet Type.
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
        let running = Running {
            child: Mutex::new(child),
            stand_in,
            port,
            password,
            #[cfg(windows)]
            _job: job,
        };
        running.wait_until_ready(agent)?;
        Ok(running)
    }

    fn address(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    fn alive(&self) -> bool {
        matches!(lock(&self.child).try_wait(), Ok(None))
    }

    fn ask(&self, agent: &ureq::Agent, path: &str, content_type: &str, body: &[u8]) -> anyhow::Result<ureq::http::Response<ureq::Body>> {
        agent
            .post(format!("{}{path}", self.address()))
            .header("Authorization", format!("Bearer {}", self.password))
            .header("Content-Type", content_type)
            .send(body)
            .context("The voice's engine didn't answer")
    }

    fn wait_until_ready(&self, agent: &ureq::Agent) -> anyhow::Result<()> {
        let started = Instant::now();
        let url = format!("{}/health", self.address());
        while started.elapsed() < START_LIMIT {
            if let Some(status) = lock(&self.child).try_wait()? {
                anyhow::bail!("the voice's engine stopped while starting ({status})");
            }
            let answer = agent.get(&url).config().timeout_global(Some(Duration::from_secs(2))).build().call();
            if answer.is_ok_and(|a| a.status().is_success()) {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        anyhow::bail!("the voice's engine took too long to start")
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        // On a Mac and Linux `wait` closes our end of the pipe, and the script stops the helper.
        #[cfg(not(unix))]
        let _ = lock(&self.child).kill();
        let _ = lock(&self.child).wait();
    }
}

/// A port nothing is using: the system picks one, and we let it go for the helper to take.
fn free_port() -> anyhow::Result<u16> {
    let probe = std::net::TcpListener::bind(("127.0.0.1", 0)).context("Couldn't find a free port")?;
    Ok(probe.local_addr()?.port())
}

fn random_password() -> anyhow::Result<String> {
    let mut bytes = [0u8; 32];
    aws_lc_rs::rand::fill(&mut bytes).map_err(|_| anyhow::anyhow!("the system gave no random numbers"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// A Windows "job object": every program in it is closed when the job's last handle goes.
/// Quiet Type holds the only one, so however it ends, the helper ends too.
#[cfg(windows)]
mod job {
    use std::os::windows::io::AsRawHandle;

    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
    };

    pub struct Job(HANDLE);

    // SAFETY: a job handle may be used and closed from any thread.
    unsafe impl Send for Job {}
    // Shared only to be kept: nothing uses the handle until it is closed, once, at the end.
    unsafe impl Sync for Job {}

    impl Job {
        pub fn new() -> anyhow::Result<Job> {
            // SAFETY: plain Win32 calls; the struct is initialised and its true size is given.
            unsafe {
                let job = Job(CreateJobObjectW(None, None)?);
                let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                SetInformationJobObject(
                    job.0,
                    JobObjectExtendedLimitInformation,
                    &limits as *const _ as *const _,
                    std::mem::size_of_val(&limits) as u32,
                )?;
                Ok(job)
            }
        }

        pub fn add(&self, child: &std::process::Child) -> anyhow::Result<()> {
            // SAFETY: both handles are open: we own the job, and `child` is borrowed.
            unsafe { AssignProcessToJobObject(self.0, HANDLE(child.as_raw_handle())) }?;
            Ok(())
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: we own this handle and close it exactly once.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn graphics_cards_are_read_from_the_helpers_list() {
        let list = "Available devices:\n  Vulkan0: Intel(R) Graphics (8035 MiB, 7378 MiB free)\n  Vulkan1: NVIDIA GeForce RTX 3050 6GB Laptop GPU (6002 MiB, 5234 MiB free)\n";
        assert_eq!(super::cards_in(list), [("Intel(R) Graphics".to_string(), 8035), ("NVIDIA GeForce RTX 3050 6GB Laptop GPU".to_string(), 6002)]);
        assert!(super::cards_in("Available devices:\n").is_empty());
    }

    use super::*;

    #[test]
    fn the_charger_can_be_asked_about() {
        println!("plugged in: {}", plugged_in());
        assert!(REST_AFTER < REST_AFTER_PLUGGED_IN);
    }

    /// The process a kept `sleep` runs as, once it is there.
    #[cfg(unix)]
    fn sleeper(seconds: &str) -> (Child, String) {
        let child = kept(Path::new("/bin/sleep")).arg(seconds).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        for _ in 0..50 {
            std::thread::sleep(Duration::from_millis(100));
            let found = Command::new("pgrep").args(["-P", &child.id().to_string(), "-x", "sleep"]).output().unwrap();
            let id = String::from_utf8_lossy(&found.stdout).trim().to_string();
            if !id.is_empty() {
                return (child, id);
            }
        }
        panic!("the helper never started");
    }

    #[test]
    #[cfg(unix)]
    fn the_helper_ends_when_quiet_type_does() {
        let (mut child, helper) = sleeper("300");
        let runs = || Command::new("kill").args(["-0", &helper]).stderr(Stdio::null()).status().unwrap().success();
        assert!(runs());
        drop(child.stdin.take()); // what the system does when Quiet Type ends or crashes
        let from = Instant::now();
        while matches!(child.try_wait(), Ok(None)) && from.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(!runs(), "the helper is gone");
    }

    #[test]
    #[cfg(unix)]
    fn a_helper_that_ends_by_itself_is_noticed() {
        let (mut child, _) = sleeper("1");
        let from = Instant::now();
        while matches!(child.try_wait(), Ok(None)) {
            assert!(from.elapsed() < Duration::from_secs(5), "the script outlived the helper");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn a_charger_is_told_from_a_battery() {
        let dir = std::env::temp_dir().join(format!("quiet-type-power-{}", std::process::id()));
        let add = |name: &str, what: &[(&str, &str)]| {
            std::fs::create_dir_all(dir.join(name)).unwrap();
            what.iter().for_each(|(f, text)| std::fs::write(dir.join(name).join(f), text).unwrap());
        };
        assert!(!mains_in(&dir), "can't look: never drain a battery by mistake");
        std::fs::create_dir_all(&dir).unwrap();
        assert!(mains_in(&dir), "no battery: a desktop PC");
        add("mouse", &[("type", "Battery\n"), ("scope", "Device\n")]);
        assert!(mains_in(&dir), "a mouse's battery doesn't count");
        add("BAT0", &[("type", "Battery\n")]);
        add("AC", &[("type", "Mains\n"), ("online", "0\n")]);
        add("pen", &[("type", "USB\n"), ("scope", "Device\n"), ("online", "1\n")]);
        assert!(!mains_in(&dir), "on battery, whatever a pen's charger says");
        add("AC", &[("online", "1\n")]);
        assert!(mains_in(&dir), "the charger is in");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn old_macs_go_without_the_helper() {
        for (version, fine) in [("11.7.10", false), ("13.2.1", false), ("13.3", true), ("14.0\n", true), ("26.1", true), ("", false)] {
            assert_eq!(at_least_13_3(version), fine, "{version}");
        }
    }

    #[test]
    fn passwords_are_long_and_never_the_same() {
        let (a, b) = (random_password().unwrap(), random_password().unwrap());
        assert_eq!(a.len(), 64);
        assert_ne!(a, b);
    }

    #[test]
    fn a_free_port_is_really_free() {
        let port = free_port().unwrap();
        assert!(std::net::TcpListener::bind(("127.0.0.1", port)).is_ok());
    }
}
