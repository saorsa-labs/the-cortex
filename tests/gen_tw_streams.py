"""Write paired sample streams for the Lean and Rust differential.

This is a test harness. It is not a proof.
"""

import random


def emit(pairs):
    print(" ".join(str(n) for pair in pairs for n in pair))


def main():
    random.seed(5)
    emit([])
    emit([(1, 1)] * 8)
    emit([(-3, -3)] * 64)
    emit([(0, 0)] * 8)
    emit([(4, -1), (-2, 5), (1, 1), (0, -4)] * 4)
    emit([(i % 7 - 3, (i * 3) % 5 - 2) for i in range(100)])
    emit([(1, -1)] * 4096)
    emit([(-2, -2)] * 80)
    # Zeros are neither worse nor better, so the trial stays open through the
    # looks past 128 and ends rejected, and the period ends at the last look.
    emit([(0, 0)] * 200)
    emit([(0, 0)] * 4096)
    for _ in range(40):
        length = random.choice([0, 1, 7, 8, 9, 15, 16, 32, 63, 64, 65, 128, 200])
        emit([(random.randint(-30, 40), random.randint(-30, 40)) for _ in range(length)])


if __name__ == "__main__":
    main()
