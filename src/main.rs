use std::env;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;
use std::os::unix::process::CommandExt;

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

fn main() {
    let builtins = ["exit", "echo", "type", "pwd", "cd"];

    loop {
        print!("$ ");
        let _ = io::stdout().flush();

        let mut input = String::new();
        match io::stdin().read_line(&mut input) {
            Ok(0) => break,
            Ok(_) => {}
            Err(_) => continue,
        }

        let args = parse_arguments(input.trim());
        if args.is_empty() {
            continue;
        }

        let command = &args[0];
        let cmd_args = &args[1..];

        match command.as_str() {
            "exit" => {
                std::process::exit(0);
            }
            "echo" => {
                println!("{}", cmd_args.join(" "));
            }
            "pwd" => {
                match env::current_dir() {
                    Ok(path) => println!("{}", path.display()),
                    Err(e) => eprintln!("pwd: error: {}", e),
                }
            }
            "type" => {
                if let Some(cmd_to_check) = cmd_args.first() {
                    if builtins.contains(&cmd_to_check.as_str()) {
                        println!("{} is a shell builtin", cmd_to_check);
                    } else if let Some(path) = find_in_path(cmd_to_check) {
                        println!("{} is {}", cmd_to_check, path.display());
                    } else {
                        println!("{}: not found", cmd_to_check);
                    }
                } else {
                    eprintln!("type: missing argument");
                }
            }
            "cd" => {
                let target_dir = cmd_args.first().map(|s| s.as_str()).unwrap_or("~");
                
                let resolved_path = if target_dir == "~" {
                    match env::var_os("HOME") {
                        Some(home_path) => PathBuf::from(home_path),
                        None => {
                            eprintln!("cd: HOME directory not set");
                            continue;
                        }
                    }
                } else {
                    PathBuf::from(target_dir)
                };

                if let Err(_) = env::set_current_dir(&resolved_path) {
                    eprintln!("cd: {}: No such file or directory", target_dir);
                }
            }
            _ => {
                if let Some(path) = find_in_path(command) {
                    let mut child = Command::new(path);
                    
                    child.arg0(command); 
                    
                    child.args(cmd_args);
                    
                    if let Err(e) = child.status() {
                        eprintln!("Error executing {}: {}", command, e);
                    }
                } else {
                    println!("{}: command not found", command);
                }
            }
        }
    }
}