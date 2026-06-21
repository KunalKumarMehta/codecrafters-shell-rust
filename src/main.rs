#[allow(unused_imports)]
use std::io::{self, Write};

fn main() {
    loop {
        print!("$ ");
        if io::stdout().flush().is_err() {
            eprintln!("Failed to flush stdout");
            continue;
        }

        let mut input = String::new();
        if io::stdin().read_line(&mut input).is_err() {
            eprintln!("Failed to read input");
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
            "type" => match args {
                "echo" | "exit" | "type" => println!("{} is a shell builtin", args),
                _ => println!("{}: not found", args),
            },
            _ => println!("{}: command not found", command),
        }
    }
}