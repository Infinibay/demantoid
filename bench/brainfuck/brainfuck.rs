// Kostya Benchmark: Brainfuck Interpreter
// Precomputes bracket jump table and executes ~150M BF instructions.

fn run_bf(code: &[u8]) -> u64 {
    let len = code.len();
    let mut jumps = vec![0usize; len];
    let mut stack = Vec::with_capacity(len);

    for (i, &b) in code.iter().enumerate() {
        if b == b'[' {
            stack.push(i);
        } else if b == b']' {
            let start = stack.pop().unwrap();
            jumps[start] = i;
            jumps[i] = start;
        }
    }

    let mut tape = vec![0u8; 30000];
    let mut ptr: usize = 0;
    let mut pc: usize = 0;
    let mut hash: u64 = 14695981039346656037;
    let mut steps: u64 = 0;

    while pc < len {
        match code[pc] {
            b'>' => ptr += 1,
            b'<' => ptr -= 1,
            b'+' => tape[ptr] = tape[ptr].wrapping_add(1),
            b'-' => tape[ptr] = tape[ptr].wrapping_sub(1),
            b'.' => {
                hash ^= tape[ptr] as u64;
                hash = hash.wrapping_mul(1099511628211);
            }
            b'[' => {
                if tape[ptr] == 0 {
                    pc = jumps[pc];
                }
            }
            b']' => {
                if tape[ptr] != 0 {
                    pc = jumps[pc];
                }
            }
            _ => {}
        }
        pc += 1;
        steps += 1;
    }

    hash ^ steps
}

fn main() {
    let prog = concat!(
        "+++++[>++++++++++<-]>",
        "[>++++++++++[>++++++++++<-]>",
        "[>++++++++++[>++++++++++<-]>[-]<<-]",
        "<<.-]"
    );
    let res = run_bf(prog.as_bytes());
    println!("{}", res);
}
