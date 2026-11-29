#!/bin/sh
# 使い方:
#   ./run.sh                   ビルドして QEMU で起動
#   ./run.sh usb   /dev/sdX1   ビルドして USB の ESP に書き込む（実機テスト用）
#   ./run.sh fetch /dev/sdX1   実機で生成したログを USB から hw-logs/<日時>/ に取り出す
#   ./run.sh test  [秒]        画面なしで QEMU を数秒動かし、out/screen.png と out/serial.log を保存して終了
#   ./run.sh soak  [分]        長時間テスト: QEMU を指定分（既定 30）動かし、1分ごとに out/soak/ へスクリーンショット
#   QEMU_RES=1366x768 ./run.sh ...   QEMU の画面解像度を指定（展示機と同じ解像度で試す）
set -e

IMG=disk.img
LOADER=loader/target/x86_64-unknown-uefi/debug/loader.efi
KERNEL=kernel/target/x86_64-unknown-none/debug/kernel
USB_LABEL=RSOS
ESP_TYPE=c12a7328-f81f-11d2-ba4b-00a0c93ec93b
# fetch で取り出すファイル（USB のルートにあるもの）
FETCH_FILES="mmap.txt gop_info.txt"

# 安全チェック: リムーバブル / ESP タイプ / ラベル RSOS のパーティションだけを扱う
check_usb() {
  DEV="$1"
  if [ -z "$DEV" ] || [ ! -b "$DEV" ]; then
    echo "error: ブロックデバイスを指定してください (例: ./run.sh $MODE /dev/sda1)" >&2
    exit 1
  fi
  RM=$(lsblk -dno RM "$DEV" | tr -d ' ')
  LABEL=$(lsblk -dno LABEL "$DEV")
  PTYPE=$(lsblk -dno PARTTYPE "$DEV")
  if [ "$RM" != "1" ] || [ "$LABEL" != "$USB_LABEL" ] || [ "$PTYPE" != "$ESP_TYPE" ]; then
    echo "error: $DEV はリムーバブルな ESP (ラベル $USB_LABEL) ではありません" >&2
    echo "       RM=$RM LABEL=$LABEL PARTTYPE=$PTYPE" >&2
    exit 1
  fi
}

# 自動マウント済みならそこを使い、なければ udisksctl でマウント（sudo 不要）。結果は $MNT
mount_usb() {
  MNT=$(findmnt -nro TARGET -S "$DEV" | head -n1)
  if [ -z "$MNT" ]; then
    udisksctl mount -b "$DEV" > /dev/null
    MNT=$(findmnt -nro TARGET -S "$DEV" | head -n1)
  fi
}

unmount_usb() {
  sync
  udisksctl unmount -b "$DEV" > /dev/null
}

MODE="$1"

# ---- USB からログ取り出しモード（ビルド不要） ----
if [ "$MODE" = "fetch" ]; then
  check_usb "$2"
  mount_usb
  OUT="hw-logs/$(date +%Y%m%d-%H%M%S)"
  mkdir -p "$OUT"
  for f in $FETCH_FILES; do
    if [ -f "$MNT/$f" ]; then
      cp "$MNT/$f" "$OUT/"
      echo "  $f"
    else
      echo "  $f (USB にありません)" >&2
    fi
  done
  unmount_usb
  echo "取り出し完了: $OUT/ — もう抜いて大丈夫です"
  exit 0
fi

(cd loader && cargo build)
(cd kernel && cargo build)

# ---- USB 書き込みモード ----
if [ "$MODE" = "usb" ]; then
  check_usb "$2"
  mount_usb
  mkdir -p "$MNT/EFI/BOOT"
  cp "$LOADER" "$MNT/EFI/BOOT/BOOTX64.EFI"
  cp "$KERNEL" "$MNT/kernel.elf"
  unmount_usb
  echo "書き込み完了: $DEV ($MNT) — もう抜いて大丈夫です"
  exit 0
fi

# ---- QEMU モード ----
# 起動ディスク（パーティションなしの FAT32、64MiB）を毎回作り直す
rm -f "$IMG"
mkfs.fat -C -F 32 -n RSOS "$IMG" 65536 > /dev/null
mmd -i "$IMG" ::/EFI ::/EFI/BOOT
mcopy -i "$IMG" "$LOADER" ::/EFI/BOOT/BOOTX64.EFI
mcopy -i "$IMG" "$KERNEL" ::/kernel.elf

cp /usr/share/edk2/x64/OVMF_VARS.4m.fd OVMF_VARS_4M.fd
QEMU_ARGS="-enable-kvm
  -drive if=pflash,format=raw,readonly=on,file=OVMF_CODE_4M.fd
  -drive if=pflash,format=raw,file=OVMF_VARS_4M.fd
  -drive format=raw,file=$IMG
  ${QEMU_RES:+-vga none -device VGA,xres=${QEMU_RES%x*},yres=${QEMU_RES#*x}}"

if [ "$MODE" = "test" ]; then
  # 画面なしで起動し、指定秒数後にスクリーンショットを撮って終了する（自動確認用）
  SECS="${2:-5}"
  mkdir -p out
  rm -f out/screen.png out/serial.log
  # TEST_CMDS="sendkey h;sendkey right" のように、スクリーンショットの前に QEMU モニタのコマンドを1秒おきに送れる
  (sleep "$SECS"
   echo "$TEST_CMDS" | tr ';' '\n' | while read -r c; do if [ -n "$c" ]; then echo "$c"; sleep 1; fi; done
   echo "screendump out/screen.png -f png"; sleep 1; echo quit) |
    qemu-system-x86_64 $QEMU_ARGS -display none -serial file:out/serial.log -monitor stdio > /dev/null
  echo "保存: out/screen.png, out/serial.log"
  exit 0
fi

if [ "$MODE" = "soak" ]; then
  # 長時間テスト。作業中に disk.img を作り直しても影響しないよう、イメージをコピーして使う
  MINS="${2:-30}"
  mkdir -p out/soak
  rm -f out/soak/*
  cp "$IMG" out/soak/disk.img
  cp OVMF_VARS_4M.fd out/soak/vars.fd
  SOAK_ARGS=$(echo "$QEMU_ARGS" | sed -e "s|file=$IMG|file=out/soak/disk.img|" -e "s|file=OVMF_VARS_4M.fd|file=out/soak/vars.fd|")
  (i=1; while [ "$i" -le "$MINS" ]; do sleep 60; echo "screendump out/soak/$(printf %03d "$i").png -f png"; i=$((i+1)); done; sleep 1; echo quit) |
    qemu-system-x86_64 $SOAK_ARGS -display none -serial file:out/soak/serial.log -monitor stdio > /dev/null
  echo "長時間テスト終了: out/soak/"
  exit 0
fi

qemu-system-x86_64 $QEMU_ARGS -serial stdio

# 終了後に中身を見る例:
#   mdir -i disk.img ::/
#   mtype -i disk.img ::/test.txt
