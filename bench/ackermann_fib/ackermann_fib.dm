# Deep Recursion Benchmark: tak(24, 16, 8) x 5 + fib(38)

module BenchAckermannFib

def tak(x: Int64, y: Int64, z: Int64) -> Int64
  if y < x
    tak(tak(x - 1, y, z), tak(y - 1, z, x), tak(z - 1, x, y))
  else
    z
  end
end

def fib(n: Int64) -> Int64
  if n < 2
    n
  else
    fib(n - 1) + fib(n - 2)
  end
end

def main
  sum = 0
  prev = 9
  i = 0
  while i < 5
    t = tak(24 + (prev - 9), 16, 8)
    sum += t
    prev = t
    i += 1
  end
  f = fib(38 + (prev - 9))
  total = sum + f
  puts "#{total}"
end
