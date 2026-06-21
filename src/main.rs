use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn find_in_path(command: &str) -> Option<PathBuf> {
    let path_env = env::var_os("PATH")?;
    env::split_paths(&path_env).find_map(|dir| {
        let full_path = dir.join(command);
        if full_path.is_file() {
            let metadata = fs::metadata(&full_path).ok()?;
            if metadata.permissions().mode() & 0o111 != 0 {
                return Some(full_path);
            }
        }
        None
    })
}

#[derive(PartialEq)]
enum QuoteState {
    None,
    Single,
    Double,
}

fn parse_arguments(input: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut state = QuoteState::None;
    let mut in_arg = false;
    let mut is_escaped = false;
    let mut is_double_escaped = false;

    for c in input.chars() {
        match state {
            QuoteState::Single => {
                if c == '\'' {
                    state = QuoteState::None;
                    in_arg = true;
                } else {
                    current.push(c);
                    in_arg = true;
                }
            }
            QuoteState::Double => {
                if is_double_escaped {
                    match c {
                        '"' | '\\' | '$' | '`' | '\n' => {
                            current.push(c);
                        }
                        _ => {
                            current.push('\\');
                            current.push(c);
                        }
                    }
                    in_arg = true;
                    is_double_escaped = false;
                } else {
                    match c {
                        '"' => {
                            state = QuoteState::None;
                            in_arg = true;
                        }
                        '\\' => {
                            is_double_escaped = true;
                            in_arg = true;
                        }
                        _ => {
                            current.push(c);
                            in_arg = true;
                        }
                    }
                }
            }
            QuoteState::None => {
                if is_escaped {
                    current.push(c);
                    in_arg = true;
                    is_escaped = false;
                } else {
                    match c {
                        '\\' => {
                            is_escaped = true;
                            in_arg = true;
                        }
                        '\'' => {
                            state = QuoteState::Single;
                            in_arg = true;
                        }
                        '"' => {
                            state = QuoteState::Double;
                            in_arg = true;
                        }
                        ' ' | '\t' | '\r' | '\n' => {
                            if in_arg {
                                args.push(std::mem::take(&mut current));
                                in_arg = false;
                            }
                        }
                        _ => {
                            current.push(c);
                            in_arg = true;
                        }
                    }
                }
            }
        }
    }

    if in_arg {
        args.push(current);
    }

    args
}

struct Job {
    job_number: u32,
    child: std::process::Child,
    command_str: String,
    status: String,
}

fn automatic_prompt_reap(background_jobs: &mut Vec<Job>) {
    let mut indices_to_remove = Vec::new();

    for (index, job) in background_jobs.iter_mut().enumerate() {
        if let Ok(Some(_status)) = job.child.try_wait() {
            job.status = "Done".to_string();
            if job.command_str.ends_with(" &") {
                job.command_str = job.command_str[..job.command_str.len() - 2].to_string();
            } else if job.command_str.ends_with('&') {
                job.command_str = job.command_str[..job.command_str.len() - 1].to_string();
            }
            indices_to_remove.push(index);
        }
    }

    if !indices_to_remove.is_empty() {
        let total_jobs = background_jobs.len();
        for &index in &indices_to_remove {
            let job = &background_jobs[index];
            let marker = if index == total_jobs - 1 {
                '+'
            } else if index == total_jobs - 2 {
                '-'
            } else {
                ' '
            };
            println!(
                "[{}]{}  {:<24}{}",
                job.job_number, marker, job.status, job.command_str
            );
        }
    }

    for &index in indices_to_remove.iter().rev() {
        background_jobs.remove(index);
    }
}

fn main() {
    let builtins = ["exit", "echo", "type", "pwd", "cd", "jobs"];
    let mut background_jobs: Vec<Job> = Vec::new();

    loop {
        automatic_prompt_reap(&mut background_jobs);

        print!("$ ");
        let _ = io::stdout().flush();

        let mut input = String::new();
        match io::stdin().read_line(&mut input) {
            Ok(0) => break,
            Ok(_) => {}
            Err(_) => continue,
        }

        let raw_input_trimmed = input.trim().to_string();

        let mut args = parse_arguments(&raw_input_trimmed);
        if args.is_empty() {
            continue;
        }

        let mut is_background = false;
        if args.last().map(|s| s.as_str()) == Some("&") {
            is_background = true;
            args.pop();
        }

        if args.is_empty() {
            continue;
        }

        let mut redirect_stdout_file = None;
        let mut redirect_stderr_file = None;
        let mut append_stdout = false;
        let mut append_stderr = false;

        if let Some(pos) = args.iter().position(|x| x == ">>" || x == "1>>") {
            if pos + 1 < args.len() {
                redirect_stdout_file = Some(args.remove(pos + 1));
                args.remove(pos);
                append_stdout = true;
            } else {
                eprintln!("syntax error near unexpected token `newline'");
                continue;
            }
        }

        if !append_stdout {
            if let Some(pos) = args.iter().position(|x| x == ">" || x == "1>") {
                if pos + 1 < args.len() {
                    redirect_stdout_file = Some(args.remove(pos + 1));
                    args.remove(pos);
                } else {
                    eprintln!("syntax error near unexpected token `newline'");
                    continue;
                }
            }
        }

        if let Some(pos) = args.iter().position(|x| x == "2>>") {
            if pos + 1 < args.len() {
                redirect_stderr_file = Some(args.remove(pos + 1));
                args.remove(pos);
                append_stderr = true;
            } else {
                eprintln!("syntax error near unexpected token `newline'");
                continue;
            }
        }

        if !append_stderr {
            if let Some(pos) = args.iter().position(|x| x == "2>") {
                if pos + 1 < args.len() {
                    redirect_stderr_file = Some(args.remove(pos + 1));
                    args.remove(pos);
                } else {
                    eprintln!("syntax error near unexpected token `newline'");
                    continue;
                }
            }
        }

        if args.is_empty() {
            continue;
        }

        let command = &args[0];
        let cmd_args = &args[1..];

        let open_stdout_file = |path: &str| {
            OpenOptions::new()
                .create(true)
                .write(true)
                .append(append_stdout)
                .truncate(!append_stdout)
                .open(path)
        };

        let open_stderr_file = |path: &str| {
            OpenOptions::new()
                .create(true)
                .write(true)
                .append(append_stderr)
                .truncate(!append_stderr)
                .open(path)
        };

        let mut stdout_writer: Box<dyn Write> = match &redirect_stdout_file {
            Some(path) => match open_stdout_file(path) {
                Ok(file) => Box::new(file),
                Err(e) => {
                    eprintln!("{}: {}", path, e);
                    continue;
                }
            },
            None => Box::new(io::stdout()),
        };

        let mut stderr_writer: Box<dyn Write> = match &redirect_stderr_file {
            Some(path) => match open_stderr_file(path) {
                Ok(file) => Box::new(file),
                Err(e) => {
                    eprintln!("{}: {}", path, e);
                    continue;
                }
            },
            None => Box::new(io::stderr()),
        };

        match command.as_str() {
            "exit" => {
                std::process::exit(0);
            }
            "echo" => {
                if let Err(e) = writeln!(stdout_writer, "{}", cmd_args.join(" ")) {
                    let _ = writeln!(stderr_writer, "echo: write error: {}", e);
                }
            }
            "pwd" => match env::current_dir() {
                Ok(path) => {
                    if let Err(e) = writeln!(stdout_writer, "{}", path.display()) {
                        let _ = writeln!(stderr_writer, "pwd: write error: {}", e);
                    }
                }
                Err(e) => {
                    let _ = writeln!(stderr_writer, "pwd: error: {}", e);
                }
            },
            "type" => {
                if let Some(cmd_to_check) = cmd_args.first() {
                    let msg = if builtins.contains(&cmd_to_check.as_str()) {
                        format!("{} is a shell builtin", cmd_to_check)
                    } else if let Some(path) = find_in_path(cmd_to_check) {
                        format!("{} is {}", cmd_to_check, path.display())
                    } else {
                        format!("{}: not found", cmd_to_check)
                    };

                    if let Err(e) = writeln!(stdout_writer, "{}", msg) {
                        let _ = writeln!(stderr_writer, "type: write error: {}", e);
                    }
                } else {
                    let _ = writeln!(stderr_writer, "type: missing argument");
                }
            }
            "cd" => {
                let target_dir = cmd_args.first().map(|s| s.as_str()).unwrap_or("~");

                let resolved_path = if target_dir == "~" {
                    match env::var_os("HOME") {
                        Some(home_path) => PathBuf::from(home_path),
                        None => {
                            let _ = writeln!(stderr_writer, "cd: HOME directory not set");
                            continue;
                        }
                    }
                } else {
                    PathBuf::from(target_dir)
                };

                if let Err(_) = env::set_current_dir(&resolved_path) {
                    let _ = writeln!(
                        stderr_writer,
                        "cd: {}: No such file or directory",
                        target_dir
                    );
                }
            }
            "jobs" => {
                let mut indices_to_remove = Vec::new();

                for (index, job) in background_jobs.iter_mut().enumerate() {
                    if let Ok(Some(_status)) = job.child.try_wait() {
                        job.status = "Done".to_string();
                        if job.command_str.ends_with(" &") {
                            job.command_str =
                                job.command_str[..job.command_str.len() - 2].to_string();
                        } else if job.command_str.ends_with('&') {
                            job.command_str =
                                job.command_str[..job.command_str.len() - 1].to_string();
                        }
                        indices_to_remove.push(index);
                    }
                }

                let total_jobs = background_jobs.len();
                for (index, job) in background_jobs.iter().enumerate() {
                    let marker = if index == total_jobs - 1 {
                        '+'
                    } else if index == total_jobs - 2 {
                        '-'
                    } else {
                        ' '
                    };

                    if let Err(e) = writeln!(
                        stdout_writer,
                        "[{}]{}  {:<24}{}",
                        job.job_number, marker, job.status, job.command_str
                    ) {
                        let _ = writeln!(stderr_writer, "jobs: write error: {}", e);
                    }
                }

                for &index in indices_to_remove.iter().rev() {
                    background_jobs.remove(index);
                }
            }
            _ => {
                if let Some(pipe_pos) = args.iter().position(|x| x == "|") {
                    let left_args = &args[0..pipe_pos];
                    let right_args = &args[pipe_pos + 1..];

                    if left_args.is_empty() || right_args.is_empty() {
                        eprintln!("syntax error near unexpected token `|'");
                        continue;
                    }

                    let left_cmd = &left_args[0];
                    let left_cmd_args = &left_args[1..];
                    let right_cmd = &right_args[0];
                    let right_cmd_args = &right_args[1..];

                    let execute_builtin_to_writer =
                        |cmd: &str, cmd_args: &[String], mut writer: Box<dyn Write>| -> bool {
                            match cmd {
                                "echo" => {
                                    let _ = writeln!(writer, "{}", cmd_args.join(" "));
                                    true
                                }
                                "type" => {
                                    if let Some(cmd_to_check) = cmd_args.first() {
                                        let msg = if builtins.contains(&cmd_to_check.as_str()) {
                                            format!("{} is a shell builtin", cmd_to_check)
                                        } else if let Some(path) = find_in_path(cmd_to_check) {
                                            format!("{} is {}", cmd_to_check, path.display())
                                        } else {
                                            format!("{}: not found", cmd_to_check)
                                        };
                                        let _ = writeln!(writer, "{}", msg);
                                    } else {
                                        let _ = writeln!(writer, "type: missing argument");
                                    }
                                    true
                                }
                                "pwd" => {
                                    if let Ok(path) = env::current_dir() {
                                        let _ = writeln!(writer, "{}", path.display());
                                    }
                                    true
                                }
                                _ => false,
                            };
                            false
                        };

                    let left_is_builtin = builtins.contains(&left_cmd.as_str());
                    let right_is_builtin = builtins.contains(&right_cmd.as_str());

                    if left_is_builtin && !right_is_builtin {
                        if let Some(right_path) = find_in_path(right_cmd) {
                            let mut right_builder = Command::new(right_path);
                            right_builder.arg0(right_cmd).args(right_cmd_args);
                            right_builder.stdin(Stdio::piped());

                            if let Some(ref file_path) = redirect_stdout_file {
                                if let Ok(file) = open_stdout_file(file_path) {
                                    right_builder.stdout(Stdio::from(file));
                                }
                            }

                            match right_builder.spawn() {
                                Ok(mut right_child) => {
                                    if let Some(mut right_stdin) = right_child.stdin.take() {
                                        execute_builtin_to_writer(
                                            left_cmd,
                                            left_cmd_args,
                                            Box::new(right_stdin),
                                        );
                                    }
                                    let _ = right_child.wait();
                                }
                                Err(e) => eprintln!("Error spawning pipeline consumer: {}", e),
                            }
                        }
                    }
                    else if !left_is_builtin && right_is_builtin {
                        if let Some(left_path) = find_in_path(left_cmd) {
                            let mut left_builder = Command::new(left_path);
                            left_builder.arg0(left_cmd).args(left_cmd_args);
                            left_builder.stdout(Stdio::piped());

                            match left_builder.spawn() {
                                Ok(mut left_child) => {
                                    if let Some(mut left_stdout) = left_child.stdout.take() {
                                        let mut buffer = Vec::new();
                                        let _ =
                                            io::Read::read_to_end(&mut left_stdout, &mut buffer);
                                    }
                                    let _ = left_child.wait();

                                    let final_writer: Box<dyn Write> = match &redirect_stdout_file {
                                        Some(path) => match open_stdout_file(path) {
                                            Ok(file) => Box::new(file),
                                            Err(_) => Box::new(io::stdout()),
                                        },
                                        None => Box::new(io::stdout()),
                                    };
                                    execute_builtin_to_writer(
                                        right_cmd,
                                        right_cmd_args,
                                        final_writer,
                                    );
                                }
                                Err(e) => eprintln!("Error spawning pipeline producer: {}", e),
                            }
                        }
                    }
                    else if !left_is_builtin && !right_is_builtin {
                        if let (Some(left_path), Some(right_path)) =
                            (find_in_path(left_cmd), find_in_path(right_cmd))
                        {
                            let mut left_builder = Command::new(left_path);
                            left_builder
                                .arg0(left_cmd)
                                .args(left_cmd_args)
                                .stdout(Stdio::piped());

                            let mut right_builder = Command::new(right_path);
                            right_builder.arg0(right_cmd).args(right_cmd_args);

                            if let Some(ref file_path) = redirect_stdout_file {
                                if let Ok(file) = open_stdout_file(file_path) {
                                    right_builder.stdout(Stdio::from(file));
                                }
                            }

                            match left_builder.spawn() {
                                Ok(mut left_child) => {
                                    if let Some(left_stdout) = left_child.stdout.take() {
                                        right_builder.stdin(Stdio::from(left_stdout));
                                        match right_builder.spawn() {
                                            Ok(mut right_child) => {
                                                let _ = left_child.wait();
                                                let _ = right_child.wait();
                                            }
                                            Err(e) => eprintln!("Error consumer: {}", e),
                                        }
                                    }
                                }
                                Err(e) => eprintln!("Error producer: {}", e),
                            }
                        }
                    }
                } else {
                    if let Some(path) = find_in_path(command) {
                        let mut child = Command::new(path);
                        child.arg0(command);
                        child.args(cmd_args);

                        if let Some(ref file_path) = redirect_stdout_file {
                            match open_stdout_file(file_path) {
                                Ok(file) => {
                                    child.stdout(Stdio::from(file));
                                }
                                Err(e) => {
                                    let _ = writeln!(stderr_writer, "{}: {}", file_path, e);
                                    continue;
                                }
                            }
                        }

                        if is_background {
                            let assigned_job_number = if background_jobs.is_empty() {
                                1
                            } else {
                                background_jobs
                                    .iter()
                                    .map(|j| j.job_number)
                                    .max()
                                    .unwrap_or(0)
                                    + 1
                            };
                            match child.spawn() {
                                Ok(process) => {
                                    println!("[{}] {}", assigned_job_number, process.id());
                                    background_jobs.push(Job {
                                        job_number: assigned_job_number,
                                        child: process,
                                        command_str: raw_input_trimmed.clone(),
                                        status: "Running".to_string(),
                                    });
                                }
                                Err(e) => {
                                    let _ = writeln!(stderr_writer, "Error background: {}", e);
                                }
                            }
                        } else {
                            if let Err(e) = child.status() {
                                let _ = writeln!(stderr_writer, "Error executing: {}", e);
                            }
                        }
                    } else {
                        let _ = writeln!(stdout_writer, "{}: command not found", command);
                    }
                }
            }
        }
    }
}
