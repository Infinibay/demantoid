# Kostya Benchmark: Brainfuck Interpreter
# Precomputes bracket jump table and executes ~150M BF instructions.

module BenchBrainfuck

def run_bf(code: StrView) -> UInt64
  len = code.byte_len
  mut ops = Array[UInt8].with_capacity(len.to_u64)
  mut jumps = Array[Int64].with_capacity(len.to_u64)
  mut stack = Array[Int64].with_capacity(len.to_u64)

  i = 0
  while i < len
    ops.push!(code[i])
    jumps.push!(0)
    stack.push!(0)
    i += 1
  end

  sp = 0
  i = 0
  while i < len
    b = ops[i]
    if b == 91_u8
      stack[sp] = i
      sp += 1
    elsif b == 93_u8
      sp -= 1
      start = stack[sp]
      jumps[start] = i
      jumps[i] = start
    end
    i += 1
  end

  mut tape = Array[UInt8].with_capacity(30000_u64)
  i = 0
  while i < 30000
    tape.push!(0_u8)
    i += 1
  end

  ptr = 0
  pc = 0
  hash: UInt64 = 14695981039346656037_u64
  steps: UInt64 = 0_u64

  while pc < len
    op = ops[pc]
    if op == 62_u8
      ptr += 1
    elsif op == 60_u8
      ptr -= 1
    elsif op == 43_u8
      tape[ptr] = tape[ptr] + 1_u8
    elsif op == 45_u8
      tape[ptr] = tape[ptr] - 1_u8
    elsif op == 46_u8
      hash = hash ^ tape[ptr].to_u64
      hash = hash * 1099511628211_u64
    elsif op == 91_u8
      if tape[ptr] == 0_u8
        pc = jumps[pc]
      end
    elsif op == 93_u8
      if tape[ptr] != 0_u8
        pc = jumps[pc]
      end
    end
    pc += 1
    steps += 1_u64
  end

  hash ^ steps
end

def main
  prog = "+++++[>++++++++++<-]>[>++++++++++[>++++++++++<-]>[>++++++++++[>++++++++++<-]>[-]<<-]<<.-]"
  res = run_bf(prog)
  puts "#{res}"
end
