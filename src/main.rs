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
        io::stdin().read_line(&mut input).unwrap();
        
        let trimmed = input.trim();
        if trimmed.is_empty() {
            continue;
        }
        
        let mut parts = trimmed.split_whitespace();
        let command = parts.next().unwrap();
        let args: Vec<&str> = parts.collect();
        
        match command {
            "exit" => { /* ... */ }
            "echo" => { /* ... */ }
            "type" => { /* ... */ }
            _ => {
                let current_path = std::env::var_os("PATH").unwrap_or_default();
        
                let output = command::new(command)
                    .args(&args)
                    .env("PATH", current_path)
                    .status();
        
                match output {
                    Ok(_) => {
                    }
                    Err(_) => {
                        println!("{}: command not found", command);
                    }
                }
            }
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
        if !metadata.is_file() {
            return false;
        }
        return true;
    }
    false
}