use std::env;
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

struct Job {
    job_number: u32,
    child: Child,
    command_str: String,
    status: String,
}

struct JobManager {
    jobs: Vec<Job>,
}

impl JobManager {
    fn new() -> Self {
        Self { jobs: Vec::new() }
    }

    fn mark_done(&mut self) {
        for job in &mut self.jobs {
            if job.status == "Running" {
                if let Ok(Some(_)) = job.child.try_wait() {
                    job.status = "Done".to_string();
                }
            }
        }
    }

    fn reap_before_prompt(&mut self) {
        self.mark_done();
        let mut to_remove = Vec::new();
        let total = self.jobs.len();

        for (i, job) in self.jobs.iter().enumerate() {
            if job.status == "Done" {
                let marker = if i == total.saturating_sub(1) { '+' } else if i == total.saturating_sub(2) { '-' } else { ' ' };
                println!("[{}]{}  {:<24}{}", job.job_number, marker, job.status, job.command_str);
                to_remove.push(i);
            }
        }

        for &i in to_remove.iter().rev() {
            self.jobs.remove(i);
        }
    }

    fn print_all(&mut self, out: &mut dyn Write) {
        let total = self.jobs.len();
        for (i, job) in self.jobs.iter().enumerate() {
            let marker = if i == total.saturating_sub(1) { '+' } else if i == total.saturating_sub(2) { '-' } else { ' ' };
            let suffix = if job.status == "Running" { " &" } else { "" };
            let _ = writeln!(out, "[{}]{}  {:<24}{}{}", job.job_number, marker, job.status, job.command_str, suffix);
        }
    }

    fn cleanup_done(&mut self) {
        self.jobs.retain(|j| j.status == "Running");
    }

    fn add(&mut self, child: Child, command_str: String) {
        let job_number = self.jobs.iter().map(|j| j.job_number).max().unwrap_or(0) + 1;
        println!("[{}] {}", job_number, child.id());
        self.jobs.push(Job {
            job_number,
            child,
            command_str,
            status: "Running".to_string(),
        });
    }
}

fn find_in_path(command: &str) -> Option<PathBuf> {
    env::var_os("PATH")?.to_string_lossy().split(':').find_map(|dir| {
        let path = PathBuf::from(dir).join(command);
        (path.is_file() && path.metadata().ok()?.permissions().mode() & 0o111 != 0).then_some(path)
    })
}

#[derive(PartialEq)]
enum Quote { None, Single, Double }

fn parse_arguments(input: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let (mut state, mut in_arg, mut esc, mut d_esc) = (Quote::None, false, false, false);

    for c in input.chars() {
        match state {
            Quote::Single => {
                if c == '\'' { state = Quote::None; } else { current.push(c); }
                in_arg = true;
            }
            Quote::Double => {
                if d_esc {
                    if !matches!(c, '"' | '\\' | '$' | '`' | '\n') { current.push('\\'); }
                    current.push(c); 
                    d_esc = false;
                } else if c == '"' { state = Quote::None; }
                else if c == '\\' { d_esc = true; }
                else { current.push(c); }
                in_arg = true;
            }
            Quote::None => {
                if esc { 
                    current.push(c); esc = false; in_arg = true; 
                } else {
                    match c {
                        '\\' => { esc = true; in_arg = true; }
                        '\'' => { state = Quote::Single; in_arg = true; }
                        '"'  => { state = Quote::Double; in_arg = true; }
                        ' ' | '\t' | '\r' | '\n' => {
                            if in_arg { 
                                args.push(std::mem::take(&mut current)); 
                                in_arg = false; 
                            }
                        }
                        _ => { current.push(c); in_arg = true; }
                    }
                }
            }
        }
    }
    if in_arg { args.push(current); }
    args
}

struct Redirections {
    stdout: Option<(String, bool)>, 
    stderr: Option<(String, bool)>,
}

impl Redirections {
    fn extract(args: &mut Vec<String>) -> Self {
        let pop_redir = |args: &mut Vec<String>, tokens: &[&str]| -> Option<String> {
            let pos = args.iter().position(|x| tokens.contains(&x.as_str()))?;
            if pos + 1 < args.len() {
                let file = args.remove(pos + 1);
                args.remove(pos);
                Some(file)
            } else {
                eprintln!("syntax error near unexpected token `newline'");
                None
            }
        };

        Self {
            stdout: pop_redir(args, &[">>", "1>>"]).map(|f| (f, true))
                .or_else(|| pop_redir(args, &[">", "1>"]).map(|f| (f, false))),
            stderr: pop_redir(args, &["2>>"]).map(|f| (f, true))
                .or_else(|| pop_redir(args, &["2>"]).map(|f| (f, false))),
        }
    }

    fn apply_to_command(&self, cmd: &mut Command) -> io::Result<()> {
        if let Some((path, append)) = &self.stdout {
            let file = OpenOptions::new().create(true).write(true).append(*append).truncate(!*append).open(path)?;
            cmd.stdout(Stdio::from(file));
        }
        if let Some((path, append)) = &self.stderr {
            let file = OpenOptions::new().create(true).write(true).append(*append).truncate(!*append).open(path)?;
            cmd.stderr(Stdio::from(file));
        }
        Ok(())
    }
}

fn is_builtin(cmd: &str) -> bool {
    matches!(cmd, "exit" | "echo" | "type" | "pwd" | "cd" | "jobs")
}

fn execute_builtin(cmd: &str, args: &[String], out: &mut dyn Write, err: &mut dyn Write, jobs: &mut JobManager) -> bool {
    match cmd {
        "exit" => std::process::exit(0),
        "echo" => { let _ = writeln!(out, "{}", args.join(" ")); }
        "pwd"  => {
            if let Ok(path) = env::current_dir() { let _ = writeln!(out, "{}", path.display()); }
        }
        "type" => {
            if let Some(arg) = args.first() {
                let msg = if is_builtin(arg) { format!("{} is a shell builtin", arg) }
                          else if let Some(p) = find_in_path(arg) { format!("{} is {}", arg, p.display()) }
                          else { format!("{}: not found", arg) };
                let _ = writeln!(out, "{}", msg);
            }
        }
        "cd" => {
            let target = args.first().map(String::as_str).unwrap_or("~");
            let path = if target == "~" { 
                PathBuf::from(env::var("HOME").unwrap_or_default()) 
            } else { 
                PathBuf::from(target) 
            };
            
            if env::set_current_dir(&path).is_err() { 
                let _ = writeln!(err, "cd: {}: No such file or directory", target); 
            }
        }
        "jobs" => {
            jobs.mark_done();
            jobs.print_all(out);
            jobs.cleanup_done();
        }
        _ => return false,
    }
    true
}

fn run_pipeline(commands: Vec<Vec<String>>, jobs: &mut JobManager) {
    let mut children = Vec::new();
    let mut prev_stdout = None;
    let mut builtin_buffer: Option<Vec<u8>> = None;
    let num_cmds = commands.len();

    for (i, mut args) in commands.into_iter().enumerate() {
        if args.is_empty() { continue; }
        let cmd = args.remove(0);

        if is_builtin(&cmd) {
            let mut out_buf = Vec::new();
            let mut err_buf = Vec::new(); 
            
            execute_builtin(&cmd, &args, &mut out_buf, &mut err_buf, jobs);

            if i < num_cmds - 1 {
                builtin_buffer = Some(out_buf);
            } else {
                let _ = io::stdout().write_all(&out_buf);
            }
            continue;
        } 

        if let Some(path) = find_in_path(&cmd) {
            let mut process = Command::new(path);
            process.arg0(&cmd);
            process.args(&args);

            if let Some(buf) = builtin_buffer.take() {
                process.stdin(Stdio::piped());
                builtin_buffer = Some(buf); 
            } else if let Some(prev) = prev_stdout.take() {
                process.stdin(prev);
            } else {
                process.stdin(Stdio::inherit());
            }

            if i < num_cmds - 1 {
                process.stdout(Stdio::piped());
            } else {
                process.stdout(Stdio::inherit());
            }

            match process.spawn() {
                Ok(mut child) => {
                    if let Some(buf) = builtin_buffer.take() {
                        if let Some(mut stdin) = child.stdin.take() {
                            let _ = stdin.write_all(&buf);
                        } 
                    }
                    if let Some(stdout) = child.stdout.take() {
                        prev_stdout = Some(Stdio::from(stdout));
                    }
                    children.push(child);
                }
                Err(e) => { eprintln!("Error spawning {}: {}", cmd, e); break; }
            }
        } else {
            eprintln!("{}: command not found", cmd);
            break;
        }
    }
    
    for mut child in children { let _ = child.wait(); }
}

fn execute_single_command(mut args: Vec<String>, is_bg: bool, cmd_str: String, jobs: &mut JobManager) {
    let redirs = Redirections::extract(&mut args);
    let cmd = args.remove(0);

    let mut out_writer: Box<dyn Write> = match &redirs.stdout {
        Some((p, append)) => {
            match OpenOptions::new().create(true).write(true).append(*append).truncate(!*append).open(p) {
                Ok(f) => Box::new(f),
                Err(e) => { eprintln!("Error: {}", e); return; }
            }
        }
        None => Box::new(io::stdout()),
    };

    let mut err_writer: Box<dyn Write> = match &redirs.stderr {
        Some((p, append)) => {
            match OpenOptions::new().create(true).write(true).append(*append).truncate(!*append).open(p) {
                Ok(f) => Box::new(f),
                Err(e) => { eprintln!("Error: {}", e); return; }
            }
        }
        None => Box::new(io::stderr()),
    };

    if execute_builtin(&cmd, &args, &mut *out_writer, &mut *err_writer, jobs) { 
        return; 
    }

    if let Some(path) = find_in_path(&cmd) {
        let mut process = Command::new(path);
        process.arg0(&cmd).args(&args);

        if let Err(e) = redirs.apply_to_command(&mut process) {
            eprintln!("Redirection error: {}", e);
            return;
        }

        match process.spawn() {
            Ok(mut child) => {
                if is_bg {
                    jobs.add(child, cmd_str);
                } else {
                    let _ = child.wait();
                }
            }
            Err(e) => eprintln!("Execution error: {}", e),
        }
    } else {
        eprintln!("{}: command not found", cmd);
    }
}

fn process_line(input: String, jobs: &mut JobManager) {
    let mut args = parse_arguments(input.trim());
    if args.is_empty() { return; }

    let is_bg = if args.last().map(String::as_str) == Some("&") { 
        args.pop(); 
        true 
    } else { 
        false 
    };
    
    if args.is_empty() { return; }

    if args.contains(&"|".to_string()) {
        let cmds: Vec<Vec<String>> = args.split(|x| x == "|").map(|s| s.to_vec()).collect();
        run_pipeline(cmds, jobs);
    } else {
        let cmd_str = args.join(" ");
        execute_single_command(args, is_bg, cmd_str, jobs);
    }
}

fn main() {
    let mut jobs = JobManager::new();

    loop {
        jobs.reap_before_prompt();
        print!("$ ");
        let _ = io::stdout().flush();

        let mut input = String::new();
        if io::stdin().read_line(&mut input).unwrap_or(0) == 0 { break; }

        process_line(input, &mut jobs);
    }
}