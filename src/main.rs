use std::env;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

fn find_in_path(command: &str) -> Option<std::path::PathBuf> {
    if let Ok(path_env) = env::var("PATH") {
        for dir in env::split_paths(&path_env) {
            let full_path = dir.join(command);
            if full_path.is_file() {
                if let Ok(metadata) = fs::metadata(&full_path) {
                    if metadata.permissions().mode() & 0o111 != 0 {
                        return Some(full_path);
                    }
                }
            }
        }
    }
    None
}

fn main() {
    let builtins = ["exit", "echo", "type", "pwd", "cd"];

    loop {
        print!("$ ");
        io::stdout().flush().unwrap();

        let mut input = String::new();
        match io::stdin().read_line(&mut input) {
            Ok(0) => break,
            Ok(_) => {}
            Err(_) => continue,
        }

        let trimmed = input.trim();
        if trimmed.is_empty() {
            continue;
        }

        let args: Vec<&str> = trimmed.split_whitespace().collect();
        let command = args[0];

        match command {
            "exit" => {
                std::process::exit(0);
            }
            "echo" => {
                println!("{}", args[1..].join(" "));
            }
            "pwd" => {
                match env::current_dir() {
                    Ok(path) => println!("{}", path.display()),
                    Err(e) => println!("Error getting current directory: {}", e),
                }
            }
            "type" => {
                if args.len() < 2 {
                    continue;
                }
                let cmd_to_check = args[1];
                if builtins.contains(&cmd_to_check) {
                    println!("{} is a shell builtin", cmd_to_check);
                } else if let Some(path) = find_in_path(cmd_to_check) {
                    println!("{} is {}", cmd_to_check, path.display());
                } else {
                    println!("{}: not found", cmd_to_check);
                }
            }
            "cd" => {
                if args.len() < 2 {
                    continue;
                }
                let target_dir = args[1];
                
                let resolved_path = if target_dir == "~" {
                    match env::var("HOME") {
                        Ok(home_path) => std::path::PathBuf::from(home_path),
                        Err(_) => {
                            println!("cd: HOME not set");
                            continue;
                        }
                    }
                } else {
                    std::path::PathBuf::from(target_dir)
                };
            
                if let Err(_) = env::set_current_dir(&resolved_path) {
                    println!("cd: {}: No such file or directory", target_dir);
                }
            }
            _ => {
                if let Some(_) = find_in_path(command) {
                    let mut child = std::process::Command::new(command);
                    if args.len() > 1 {
                        child.args(&args[1..]);
                    }
                    match child.status() {
                        Ok(_) => {}
                        Err(e) => println!("Error executing {}: {}", command, e),
                    }
                } else {
                    println!("{}: command not found", command);
                }
            }
        }
    }
}