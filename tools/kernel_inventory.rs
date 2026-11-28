use std::fs;
use std::path::Path;
use std::io;

fn main() {
    let target_dir = std::env::current_dir().unwrap().join("kernel");
    let keywords = ["VBAR_EL1", "DAIF", "SCTLR_EL1", "TCR_EL1", "TTBR0_EL1", "TTBR1_EL1", "GICv2", "GICv3", "GENI", "QUP", "SPI", "ILI7807S"]; 
    
    let mut total_files = 0;
    let mut scanned_files = 0;
    let mut skipped_files = 0;
    let mut matches_found = 0;

    if !target_dir.exists() {
        eprintln!("Error: Target directory {} does not exist", target_dir.display());
        return;
    }

    if !target_dir.is_dir() {
        eprintln!("Error: Target path {} is not a directory", target_dir.display());
        return;
    }

    for entry in fs::read_dir(&target_dir).unwrap() {
        let path = entry.path();
        if path.is_dir() {
            total_files += 1;
            continue;
        }

        if path.extension().unwrap().to_str().unwrap() != "rs" {
            skipped_files += 1;
            continue;
        }

        scanned_files += 1;
        total_files += 1;

        let file_path = path.display().to_string();
        let content = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) => {
                eprintln!("Error reading {}: {}", file_path, e);
                continue;
            }
        };

        for keyword in &keywords {
            if content.to_lowercase().contains(&keyword.to_lowercase()) {
                matches_found += 1;
                println!("Found '{}' in {}", keyword, file_path);
                // Add line number detection here
            }
        }
    }

    println!("\nScanned: {} files", scanned_files);
    println!("Skipped: {} files", skipped_files);
    println!("Total: {} files", total_files);
    println!("Matches found: {}", matches_found);
}