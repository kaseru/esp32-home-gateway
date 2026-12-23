# Source with `. tools/chip.sh <chip>`: build settings per chip. Sets CHIP, TARGET, TDIR (cargo target directory), OUT
# (build output), FLASH (flash size, override with FLASH=8MB), FREQ, BOOT_AT (bootloader offset) and PARTS (partition table).
CHIP=${1:-c6}
CHIP=${CHIP#esp32}; CHIP=${CHIP#-}
[ -n "$CHIP" ] || CHIP=esp32
TDIR=target OUT=build/$CHIP FREQ=80m BOOT_AT=0x0 DEF_FLASH=4MB
case "$CHIP" in
  c6) TARGET=riscv32imac-esp-espidf OUT=build DEF_FLASH=16MB ;;
  # Same Rust target as the C6, so it needs its own directory
  c5) TARGET=riscv32imac-esp-espidf TDIR=target/c5 BOOT_AT=0x2000 DEF_FLASH=8MB ;;
  c3) TARGET=riscv32imc-esp-espidf ;;
  s3) TARGET=xtensa-esp32s3-espidf ;;
  s2) TARGET=xtensa-esp32s2-espidf BOOT_AT=0x1000 ;;
  esp32) TARGET=xtensa-esp32-espidf BOOT_AT=0x1000 FREQ=40m ;;
  h2 | h4 | p4) echo "ESP32-${CHIP^^} has no WiFi, and the gateway is set up and controlled over WiFi: not supported" >&2; exit 1 ;;
  *) echo "Unknown or unsupported chip '$1' (use c6, c5, s3, c3, s2 or esp32)" >&2; exit 1 ;;
esac
MCU=esp32$CHIP
[ "$CHIP" = esp32 ] && MCU=esp32
FLASH=${FLASH:-$DEF_FLASH}
case "$FLASH" in
  4MB) PARTS=partitions_4mb.csv ;;
  8MB) PARTS=partitions_8mb.csv ;;
  16MB) PARTS=partitions.csv ;;
  *) echo "Unknown flash size '$FLASH' (use 4MB, 8MB or 16MB)" >&2; exit 1 ;;
esac
export MCU
