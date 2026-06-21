use std::process::Command;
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
        
                let output = Command::new(command)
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