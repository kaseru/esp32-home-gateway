import sys, time, serial
port, wait_boot = sys.argv[1], float(sys.argv[2])
cmds = sys.argv[3:]
s = serial.Serial(port, 115200, timeout=0.2)
# Reset the chip: pull EN low via RTS then release, keep IO9 (DTR) high to run the app
s.dtr = False; s.rts = True; time.sleep(0.2); s.rts = False
def read_for(sec):
    end = time.time() + sec; buf = b""
    while time.time() < end:
        buf += s.read(4096)
    return buf.decode("utf-8", "replace")
print(read_for(wait_boot))
for c in cmds:
    s.write((c + "\r\n").encode()); print(read_for(2.5))
s.close()
