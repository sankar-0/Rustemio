# An English subtitle whose lines follow each other closely, so that a picture at any moment shows one: python3 lines.py shift > file.srt
import sys
W = ["Where have you been all day?", "I was waiting for you at the station.", "We have to leave before the sun comes up.", "Nobody told me about this.", "Close the door, please.", "My brother works at the hospital.", "Do you remember the old house?", "It is raining again."]
t, x = 3 + float(sys.argv[1]), 7
def s(v): n = round(v * 1000); return "%02d:%02d:%02d,%03d" % (n // 3600000, n // 60000 % 60, n // 1000 % 60, n % 1000)
for i in range(150):
    x = x * 1103515245 + 12345 & 0x7fffffff
    gap = 1.8 + (x >> 8) % 1000 / 250
    print(f"{i + 1}\n{s(t)} --> {s(t + gap - 0.1)}\n{W[i % 8]}\n"); t += gap
