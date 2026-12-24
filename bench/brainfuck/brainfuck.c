/* Kostya Benchmark: Brainfuck Interpreter
 * Precomputes bracket jump table and executes ~150M BF instructions.
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static uint64_t run_bf(const char *code) {
    size_t len = strlen(code);
    int *jumps = (int *)calloc(len, sizeof(int));
    int *stack = (int *)malloc(len * sizeof(int));
    int sp = 0;

    for (size_t i = 0; i < len; i++) {
        if (code[i] == '[') {
            stack[sp++] = (int)i;
        } else if (code[i] == ']') {
            int start = stack[--sp];
            jumps[start] = (int)i;
            jumps[i] = start;
        }
    }

    uint8_t tape[30000];
    memset(tape, 0, sizeof(tape));
    int ptr = 0;
    size_t pc = 0;
    uint64_t hash = 14695981039346656037ULL;
    uint64_t steps = 0;

    while (pc < len) {
        char op = code[pc];
        switch (op) {
            case '>': ptr++; break;
            case '<': ptr--; break;
            case '+': tape[ptr]++; break;
            case '-': tape[ptr]--; break;
            case '.':
                hash ^= (uint64_t)tape[ptr];
                hash *= 1099511628211ULL;
                break;
            case '[':
                if (tape[ptr] == 0) pc = (size_t)jumps[pc];
                break;
            case ']':
                if (tape[ptr] != 0) pc = (size_t)jumps[pc];
                break;
            default: break;
        }
        pc++;
        steps++;
    }

    free(jumps);
    free(stack);
    return hash ^ steps;
}

int main(void) {
    const char *prog =
        "+++++[>++++++++++<-]>"
        "[>++++++++++[>++++++++++<-]>"
        "[>++++++++++[>++++++++++<-]>[-]<<-]"
        "<<.-]";
    uint64_t res = run_bf(prog);
    printf("%llu\n", (unsigned long long)res);
    return 0;
}
