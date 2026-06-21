use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::Path;

fn main() {
    loop {
        print!("$ ");
        if io::stdout().flush().is_err() {
            continue;
        }

        let mut input = String::new();
        if io::stdin().read_line(&mut input).is_err() {
            continue;
        }

        let input = input.trim();
        if input.is_empty() {
            continue;
        }

        let mut parts = input.splitn(2, ' ');
        let command = parts.next().unwrap_or("");
        let args = parts.next().unwrap_or("").trim();

        match command {
            "exit" => break,
            "echo" => {
                println!("{}", args);
            }
            "type" => {
                if args.is_empty() {
                    println!("type: missing operand");
                    continue;
                }

                if args == "echo" || args == "exit" || args == "type" {
                    println!("{} is a shell builtin", args);
                } else {
                    match find_in_path(args) {
                        Some(full_path) => println!("{} is {}", args, full_path),
                        None => println!("{}: not found", args),
                    }
                }
            }
            _ => println!("{}: command not found", command),
        }
    }
}

fn find_in_path(command: &str) -> Option<String> {
    if let Ok(path_env) = env::var("PATH") {
        for path_dir in env::split_paths(&path_env) {
            let full_path = path_dir.join(command);

            if is_executable(&full_path) {
                return Some(full_path.to_string_lossy().into_owned());
            }
        }
    }
    None
}

fn is_executable(path: &Path) -> bool {
    if let Ok(metadata) = fs::metadata(path) {
        // Must be a file, not a directory
        if !metadata.is_file() {
            return false;
        }

        return true;
    }
    false
}