#!/bin/sh
# 使い方:
#   ./run.sh                 ビルドして QEMU で起動
#   ./run.sh usb /dev/sdX1   ビルドして USB の ESP に書き込む（実機テスト用）
set -e

IMG=disk.img
LOADER=loader/target/x86_64-unknown-uefi/debug/loader.efi
KERNEL=kernel/target/x86_64-unknown-none/debug/kernel
USB_LABEL=RSOS
ESP_TYPE=c12a7328-f81f-11d2-ba4b-00a0c93ec93b

(cd loader && cargo build)
(cd kernel && cargo build)

# ---- USB 書き込みモード ----
if [ "$1" = "usb" ]; then
  DEV="$2"
  if [ -z "$DEV" ] || [ ! -b "$DEV" ]; then
    echo "error: ブロックデバイスを指定してください (例: ./run.sh usb /dev/sda1)" >&2
    exit 1
  fi

  # 安全チェック: リムーバブル / ESP タイプ / ラベル RSOS のパーティションだけに書く
  RM=$(lsblk -dno RM "$DEV" | tr -d ' ')
  LABEL=$(lsblk -dno LABEL "$DEV")
  PTYPE=$(lsblk -dno PARTTYPE "$DEV")
  if [ "$RM" != "1" ] || [ "$LABEL" != "$USB_LABEL" ] || [ "$PTYPE" != "$ESP_TYPE" ]; then
    echo "error: $DEV はリムーバブルな ESP (ラベル $USB_LABEL) ではありません" >&2
    echo "       RM=$RM LABEL=$LABEL PARTTYPE=$PTYPE" >&2
    exit 1
  fi

  # 自動マウント済みならそこを使い、なければ udisksctl でマウント（sudo 不要）
  MNT=$(findmnt -nro TARGET -S "$DEV" | head -n1)
  if [ -z "$MNT" ]; then
    udisksctl mount -b "$DEV" > /dev/null
    MNT=$(findmnt -nro TARGET -S "$DEV" | head -n1)
  fi

  mkdir -p "$MNT/EFI/BOOT"
  cp "$LOADER" "$MNT/EFI/BOOT/BOOTX64.EFI"
  cp "$KERNEL" "$MNT/kernel.elf"
  sync
  udisksctl unmount -b "$DEV" > /dev/null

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
qemu-system-x86_64 -enable-kvm \
  -monitor stdio \
  -drive if=pflash,format=raw,readonly=on,file=OVMF_CODE_4M.fd \
  -drive if=pflash,format=raw,file=OVMF_VARS_4M.fd \
  -drive format=raw,file="$IMG"

# 終了後に中身を見る例:
#   mdir -i disk.img ::/
#   mtype -i disk.img ::/test.txt
