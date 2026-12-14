// SPDX-License-Identifier: GPL-3.0-or-later

//! Helper script to build and apply patches to the game.
//!
//! ```no-run
//! // To apply all current patches
//! cargo run --bin nasm-decompiler -- --patch-name udp patch-survarium --all
//!
//! // To make a patch yourself
//! cargo run --bin nasm-decompiler -- --patch-name udp parse-survarium --offset "0x00747787" --size 0x50
//! cargo run --bin nasm-decompiler -- --patch-name udp parse-patch
//! cargo run --bin nasm-decompiler -- --patch-name udp patch-survarium
//! ```

use clap::Parser;
use iced_x86::{Decoder, DecoderOptions, Formatter, Instruction, NasmFormatter};

const GAME_PATH: &str = "D:/Projects/Survarium/binaries/win32/survarium.exe";
const PATCH_DIR: &str = "./resources/patches";
const NASM_OUTPUT_DIR: &str = "./target";
const BITNESS: u32 = 32;
const HEXBYTES_COLUMN_BYTE_LENGTH: usize = 10;

/// Ensure that `nasm.exe` is installed and is in `PATH`.
#[derive(clap::Parser)]
struct Args {
    #[arg(long, default_value = NASM_OUTPUT_DIR)]
    nasm_dir: String,

    #[arg(long, env = "SURVARIUM_EXE", default_value = GAME_PATH)]
    game_path: String,

    #[arg(long, default_value = PATCH_DIR)]
    patch_dir: String,

    #[arg(long)]
    patch_name: Option<String>,

    #[command(subcommand)]
    commands: Commands,
}

#[derive(clap::Subcommand)]
enum Commands {
    /// Extract assembly at an `offset` of a given `size`.
    /// Note that this will not parse PE headers. This is a direct offset.
    ParseSurvarium {
        #[arg(long, value_parser = parse_hex)]
        offset: usize,

        #[arg(long, value_parser = parse_hex, default_value = "0xFF")]
        size: usize,
    },

    /// Print patches
    ParsePatch,

    /// Compare and print a given patch
    Match {
        #[arg(long)]
        binary: bool,
    },

    /// Apply patches
    PatchSurvarium {
        /// Apply all currently existing patches
        #[arg(long)]
        all: bool,
    },
}

fn main() {
    let Args {
        nasm_dir,
        game_path,
        patch_dir,
        patch_name,
        commands,
    } = Args::parse();

    let mut paths = PatchPaths::default();
    if !matches!(commands, Commands::PatchSurvarium { all: true }) {
        let patch_name = patch_name.expect("--patch-name must be provided");
        paths = PatchPaths::build(&patch_dir, &nasm_dir, &patch_name);
    }
    let PatchPaths {
        og_asm,
        patch_asm,
        og_bin,
        patch_bin,
    } = &paths;

    match commands {
        Commands::ParseSurvarium { offset, size } => {
            let bytes = std::fs::read(game_path).unwrap();
            let bytes = &bytes[offset..offset + size];

            let patch_file = build_patch(bytes, offset as u64);

            _ = remove_readonly(og_asm);
            std::fs::write(og_asm, &patch_file).unwrap();
            make_file_readonly(og_asm).unwrap();

            std::fs::write(patch_asm, &patch_file).unwrap();
            print_disassemble(bytes, offset as u64);
        }

        Commands::ParsePatch => {
            let rip = {
                let bytes = std::fs::read(patch_asm).unwrap();
                parse_patch_rip(&bytes)
            };
            let bytes = build_asm(patch_asm, patch_bin);
            print_disassemble(&bytes, rip);
        }

        Commands::Match { binary } => {
            let rip = {
                let bytes = std::fs::read(patch_asm).unwrap();
                parse_patch_rip(&bytes)
            };

            let og_bytes = build_asm(og_asm, og_bin);

            let game_bytes = std::fs::read(game_path).unwrap();
            let game_bytes = &game_bytes[rip as usize..rip as usize + og_bytes.len()];

            let patch_bytes = build_asm(patch_asm, patch_bin);

            if game_bytes.len() == patch_bytes.len() {
                println!("Original length matches patch length!\n")
            } else {
                println!("Original length DOES NOT match patch length!");
                println!("Patch length   : {}", patch_bytes.len());
                println!("Original length: {}", game_bytes.len());
                println!();
            }

            match binary {
                false => match functionally_same(game_bytes, &patch_bytes, rip) {
                    None => println!("Equal!"),
                    Some(diff) => {
                        println!("{diff}\n");
                    }
                },
                true => match game_bytes == patch_bytes {
                    true => println!("Equal!"),
                    false => {
                        let mut diffs = vec![];

                        let mut in_diff = None;
                        for (idx, (game_byte, patch_byte)) in
                            game_bytes.iter().zip(patch_bytes.iter()).enumerate()
                        {
                            match in_diff {
                                None if game_byte != patch_byte => {
                                    in_diff = Some(idx);
                                }
                                Some(diff_idx) if game_byte == patch_byte => {
                                    diffs.push((diff_idx, idx));
                                    in_diff = None;
                                }
                                _ => (),
                            }
                        }
                        if let Some(diff_idx) = in_diff.take() {
                            diffs.push((diff_idx, patch_bytes.len()));
                        }

                        let mut diff_str = "    ".to_string();
                        let mut prev_end = 0;
                        for (start, end) in diffs {
                            let start = start * 4;
                            let end = end * 4;
                            diff_str.push_str(&" ".repeat(start - prev_end));
                            diff_str.push_str(&"^".repeat(end - start));
                            prev_end = end;
                        }

                        println!("gm {game_bytes:02x?}");
                        println!("pc {patch_bytes:02x?}");
                        println!("{diff_str}");

                        println!("GAME:");
                        print_disassemble(game_bytes, rip);

                        println!("\nPATCH:");
                        print_disassemble(&patch_bytes, rip);
                    }
                },
            }
        }

        Commands::PatchSurvarium { all } => {
            fn get_current_time() -> u64 {
                use std::time::{SystemTime, UNIX_EPOCH};
                let start = SystemTime::now();
                let since_the_epoch = start
                    .duration_since(UNIX_EPOCH)
                    .expect("time should go forward");
                since_the_epoch.as_secs()
            }

            let mut game_bytes = std::fs::read(&game_path).unwrap();
            std::fs::write(
                format!(
                    "{game_path}_{current_time}",
                    current_time = get_current_time(),
                ),
                &game_bytes,
            )
            .unwrap();

            let mut no = 0;
            if all {
                let dir = std::fs::read_dir(&patch_dir).unwrap();
                for entry in dir {
                    let entry = entry.unwrap();
                    let filename = entry.file_name().as_encoded_bytes().to_vec();
                    let filename = String::from_utf8(filename).unwrap();
                    let Some(patch_name) = filename.strip_suffix("_patch.asm") else {
                        continue;
                    };

                    no += 1;
                    PatchPaths::build(&patch_dir, &nasm_dir, patch_name)
                        .write_patch(&mut game_bytes);
                }
            } else {
                no += 1;
                paths.write_patch(&mut game_bytes);
            }

            std::fs::write(game_path, &game_bytes).unwrap();

            println!("DONE -- Applied {no} patches")
        }
    }
}

#[derive(Default)]
struct PatchPaths {
    og_asm: String,
    patch_asm: String,
    og_bin: String,
    patch_bin: String,
}
impl PatchPaths {
    fn build(patch_dir: &str, nasm_dir: &str, patch_name: &str) -> Self {
        Self {
            og_asm: format!("{patch_dir}/{patch_name}_og.asm"),
            patch_asm: format!("{patch_dir}/{patch_name}_patch.asm"),
            og_bin: format!("{nasm_dir}/{patch_name}_og.bin"),
            patch_bin: format!("{nasm_dir}/{patch_name}_patch.bin"),
        }
    }
    fn write_patch(&self, game_bytes: &mut [u8]) {
        let Self {
            og_asm,
            patch_asm,
            og_bin,
            patch_bin,
        } = self;

        let og_bytes = build_asm(og_asm, og_bin);
        let patch_bytes = build_asm(patch_asm, patch_bin);
        assert_eq!(og_bytes.len(), patch_bytes.len());

        let rip = {
            let bytes = std::fs::read(patch_asm).unwrap();
            parse_patch_rip(&bytes)
        };
        let rip = rip as usize;
        game_bytes[rip..rip + patch_bytes.len()].copy_from_slice(&patch_bytes);
    }
}

fn parse_hex(s: &str) -> Result<usize, std::num::ParseIntError> {
    usize::from_str_radix(s.trim_start_matches("0x"), 16)
}

fn parse_patch_rip(patch: &[u8]) -> u64 {
    let rip = patch.strip_prefix(b"; rip = 0x").unwrap();
    let rip = rip
        .iter()
        .take_while(|c| **c != b'\n')
        .map(|c| char::from_u32(*c as u32).unwrap())
        .collect::<String>();
    parse_hex(&rip).unwrap() as u64
}

fn build_asm(asm_file: &str, bin_file: &str) -> Vec<u8> {
    let mut command = std::process::Command::new("nasm.exe");
    let command = command
        .arg(asm_file)
        .arg("-o")
        .arg(bin_file)
        .spawn()
        .unwrap();
    let output = command.wait_with_output().unwrap();
    if !output.status.success() {
        eprintln!(
            "{stdout}\n",
            stdout = String::from_utf8_lossy(&output.stdout),
        );

        eprintln!(
            "{stderr}\n",
            stderr = String::from_utf8_lossy(&output.stderr),
        );
        panic!();
    } else {
        std::fs::read(bin_file).unwrap()
    }
}

fn build_patch(bytes: &[u8], rip: u64) -> String {
    let mut patch = format!("; rip = 0x{rip:x}\n\nbits 32\n\n");

    let mut formatter = {
        let mut formatter = NasmFormatter::new();
        formatter.options_mut().set_digit_separator("");
        formatter.options_mut().set_first_operand_char_index(10);
        formatter
    };

    let mut decoder = Decoder::with_ip(BITNESS, bytes, 0, DecoderOptions::NONE);
    let mut instruction = Instruction::default();

    while decoder.can_decode() {
        decoder.decode_out(&mut instruction);

        formatter.format(&instruction, &mut patch);
        patch.push('\n');
    }

    patch
}

fn print_disassemble(bytes: &[u8], rip: u64) {
    let mut formatter = {
        let mut formatter = NasmFormatter::new();
        formatter.options_mut().set_digit_separator("");
        formatter.options_mut().set_first_operand_char_index(10);
        formatter
    };

    let mut decoder = Decoder::with_ip(BITNESS, bytes, rip, DecoderOptions::NONE);
    let mut instruction = Instruction::default();

    let mut buffer = String::new();
    while decoder.can_decode() {
        decoder.decode_out(&mut instruction);

        buffer.clear();
        formatter.format(&instruction, &mut buffer);

        print!("{:016X} ", instruction.ip());

        let start_index = (instruction.ip() - rip) as usize;
        let instr_bytes = &bytes[start_index..start_index + instruction.len()];
        for b in instr_bytes.iter() {
            print!("{b:02X}");
        }
        if instr_bytes.len() < HEXBYTES_COLUMN_BYTE_LENGTH {
            for _ in 0..HEXBYTES_COLUMN_BYTE_LENGTH - instr_bytes.len() {
                print!("  ");
            }
        }
        println!(" {buffer}");
    }
}

fn functionally_same(lhs: &[u8], rhs: &[u8], rip: u64) -> Option<String> {
    let mut formatter = {
        let mut formatter = NasmFormatter::new();
        formatter.options_mut().set_digit_separator("");
        formatter.options_mut().set_first_operand_char_index(10);
        formatter
    };

    let mut lhs = Decoder::with_ip(BITNESS, lhs, rip, DecoderOptions::NONE);
    let mut rhs = Decoder::with_ip(BITNESS, rhs, rip, DecoderOptions::NONE);

    let mut output = String::new();

    let mut lhs_instruction = Instruction::default();
    let mut rhs_instruction = Instruction::default();

    let mut differ: bool = false;
    while lhs.can_decode() {
        lhs.decode_out(&mut lhs_instruction);
        rhs.decode_out(&mut rhs_instruction);

        if lhs_instruction == rhs_instruction {
            formatter.format(&lhs_instruction, &mut output);
            output.push('\n');
        } else {
            output.push_str("\n>>> ");
            formatter.format(&lhs_instruction, &mut output);
            output.push('\n');

            output.push_str("<<< ");
            formatter.format(&rhs_instruction, &mut output);
            output.push_str("\n\n");

            differ = true;
        }
    }

    if differ {
        Some(output)
    } else {
        None
    }
}

fn make_file_readonly<P: AsRef<std::path::Path>>(path: P) -> std::io::Result<()> {
    let mut perms = std::fs::metadata(&path)?.permissions();
    perms.set_readonly(true);
    std::fs::set_permissions(&path, perms)
}

fn remove_readonly<P: AsRef<std::path::Path>>(path: P) -> std::io::Result<()> {
    let mut perms = std::fs::metadata(&path)?.permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perms.set_readonly(false);
    std::fs::set_permissions(&path, perms)
}
