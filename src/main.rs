use std::io::{self, Write};
use std::path::Path;

fn main() {
    loop {
        print!("$ ");
        let _ = io::stdout().flush();

        let mut input = String::new();
        if io::stdin().read_line(&mut input).is_err() || input.trim().is_empty() {
            continue;
        }

        let mut parts = input.trim().splitn(2, ' ');
        let command = parts.next().unwrap_or("");
        let args = parts.next().unwrap_or("").trim();

        match command {
            "exit" => break,
            "echo" => println!("{args}"),
            "type" if args.is_empty() => println!("type: missing operand"),
            "type" if ["echo", "exit", "type"].contains(&args) => println!("{args} is a shell builtin"),
            "type" => match find_in_path(args) {
                Some(path) => println!("{args} is {path}"),
                None => println!("{args}: not found"),
            },
            _ => println!("{command}: command not found"),
        }
    }
}

fn find_in_path(command: &str) -> Option<String> {
    // Import the Unix-specific PermissionsExt trait dynamically
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;

    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|dir| dir.join(command))
            .find(|path| {
                if !path.is_file() {
                    return false;
                }
                #[cfg(unix)]
                {
                    if let Ok(metadata) = path.metadata() {
                        return metadata.permissions().mode() & 0o111 != 0;
                    }
                    false
                }
                #[cfg(not(unix))]
                true
            })
            .map(|path| path.to_string_lossy().into_owned())
    })
}