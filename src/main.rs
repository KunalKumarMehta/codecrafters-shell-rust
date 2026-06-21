#[allow(unused_imports)]
use std::io::{self, Write};

fn main() {
    loop {
        print!("$ ");
        io::stdout().flush().unwrap();

        let mut command = String::new();
        io::stdin().read_line(&mut command).unwrap();

        let trimmed_command = command.trim();

        if trimmed_command == "exit 0" {
            break;
        } else {
            println!("{}: command not found", trimmed_command);
        }
    }
}