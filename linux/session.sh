#!/usr/bin/env bash
# A session of its own for larp, without a desktop: gamescope straight on the card (its DRM backend), the user's
# PipeWire for sound, and linux/run.sh inside it. When the game ends, so does the session.
#
#   linux/session.sh [--print-command] [linux/run.sh arguments]
#   linux/session.sh --desktop-entry
#
# Why: on a card of 8 GB, where the title already runs close to the card's limit, the desktop's compositor and its
# clients hold card memory the game could use: GNOME or KDE up to about 400 MB, and up to 0.9 GB measured with GNOME
# at 4K. NVIDIA's Linux driver, unlike its Windows counterpart under WDDM, does not fall back to system RAM when the
# card is full: the device is lost. So larp is capped below the card's memory (LARP_CARD_BUDGET), and without a
# desktop that cap can be raised by the desktop's share (LARP_SESSION_CARD_BUDGET).
#
# Two ways in:
#   - from a text console (Ctrl+Alt+F3, log in): linux/session.sh
#   - from the display manager's session menu (GDM's gear, SDDM's session list), once the entry is installed:
#       linux/session.sh --desktop-entry | sudo tee /usr/share/wayland-sessions/larp.desktop
#
# Settings, from the environment or linux.env (docs/linux.md, "A session without a desktop"):
#   LARP_SESSION_CARD_BUDGET  MB of the card larp goes by in the session (--card-budget), in place of
#                   LARP_CARD_BUDGET, which is the desktop's; "none" for no budget. Unset: LARP_CARD_BUDGET as it is.
#   LARP_SESSION_WIDTH, LARP_SESSION_HEIGHT  the screen's mode (gamescope -W/-H); else the screen's own
#   LARP_SESSION_GAME_WIDTH, LARP_SESSION_GAME_HEIGHT  the size gamescope gives the game (-w/-h), scaled to the
#                   screen; else the screen's
#   LARP_SESSION_REFRESH  a frame rate cap (gamescope -r); else none
#   LARP_SESSION_GAMESCOPE  more gamescope arguments, as words (e.g. --adaptive-sync)
#   LARP_SESSION_SCANOUT  1: gamescope may scan the game's images out directly; else 0, gamescope composes every frame
#                   (--force-composition): with direct scan-out the picture glitched on NVIDIA 620.73
#   LARP_SESSION_WSI  0: the game presents through Xwayland rather than gamescope's Vulkan layer
#                   (ENABLE_GAMESCOPE_WSI=0); else 1
# The session's own log is $LARP_LINUX_DATA/session-<date>.log (the last five kept); the game's stays play.log.
set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
# shellcheck source=/dev/null
source "$SCRIPT_DIR/common.sh"

if [[ "${1:-}" == --desktop-entry ]]; then
  cat <<EOF
[Desktop Entry]
Name=larp
Comment=larp alone under gamescope, with PipeWire
Exec=$SCRIPT_DIR/session.sh
Type=Application
DesktopNames=gamescope
EOF
  exit 0
fi
if [[ "${1:-}" == -h || "${1:-}" == --help ]]; then
  sed -n '2,32p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
  exit 0
fi
PRINT_ONLY=0
if [[ "${1:-}" == --print-command ]]; then
  PRINT_ONLY=1
  shift
fi

# linux.env, as run.sh reads it: the LARP_SESSION_* settings come from there too.
larp_load_dirs

# --- The session's card budget in place of the desktop's (run.sh passes LARP_CARD_BUDGET as --card-budget).
case "${LARP_SESSION_CARD_BUDGET:-}" in
  '') ;;
  none) export LARP_CARD_BUDGET= ;;
  *) export LARP_CARD_BUDGET="$LARP_SESSION_CARD_BUDGET" ;;
esac

# --- gamescope on the card; the game's own resolution stays run.sh's.
args=(--backend drm --force-grab-cursor)
[[ "${LARP_SESSION_SCANOUT:-0}" == 1 ]] || args+=(--force-composition)
[[ -z "${LARP_SESSION_WIDTH:-}" ]] || args+=(-W "$LARP_SESSION_WIDTH")
[[ -z "${LARP_SESSION_HEIGHT:-}" ]] || args+=(-H "$LARP_SESSION_HEIGHT")
[[ -z "${LARP_SESSION_GAME_WIDTH:-}" ]] || args+=(-w "$LARP_SESSION_GAME_WIDTH")
[[ -z "${LARP_SESSION_GAME_HEIGHT:-}" ]] || args+=(-h "$LARP_SESSION_GAME_HEIGHT")
[[ -z "${LARP_SESSION_REFRESH:-}" ]] || args+=(-r "$LARP_SESSION_REFRESH")
if [[ -n "${LARP_SESSION_GAMESCOPE:-}" ]]; then
  read -r -a extra <<< "$LARP_SESSION_GAMESCOPE"
  args+=("${extra[@]}")
fi
args+=(-- "$SCRIPT_DIR/run.sh" --no-tail "$@")
# Set either way: an ENABLE_GAMESCOPE_WSI=0 from linux.env or the caller must not override the session's default.
if [[ "${LARP_SESSION_WSI:-1}" == 0 ]]; then export ENABLE_GAMESCOPE_WSI=0; else export ENABLE_GAMESCOPE_WSI=1; fi

if [[ "$PRINT_ONLY" -eq 1 ]]; then
  printf 'LARP_CARD_BUDGET=%s\n' "${LARP_CARD_BUDGET:-}"
  printf 'ENABLE_GAMESCOPE_WSI=%s\n' "$ENABLE_GAMESCOPE_WSI"
  printf 'gamescope'
  printf ' %q' "${args[@]}"
  printf '\n'
  exit 0
fi

command -v gamescope >/dev/null 2>&1 || { printf 'error: gamescope is required for the session.\n' >&2; exit 1; }

mkdir -p "$LARP_LINUX_DATA"
find "$LARP_LINUX_DATA" -maxdepth 1 -name 'session-*.log' -printf '%T@ %p\n' 2>/dev/null | sort -rn | tail -n +5 \
  | cut -d' ' -f2- | while IFS= read -r old; do rm -f -- "$old"; done
exec >"$LARP_LINUX_DATA/session-$(date +%Y%m%d-%H%M%S).log" 2>&1

# --- What a desktop session would have set up. Neither a desktop's display nor its Wayland: gamescope gives the game
# its own Xwayland (DISPLAY).
: "${XDG_RUNTIME_DIR:=/run/user/$(id -u)}"
export XDG_RUNTIME_DIR XDG_SESSION_TYPE=wayland XDG_CURRENT_DESKTOP=gamescope
unset DISPLAY WAYLAND_DISPLAY

# --- PipeWire: the user's own services, socket-started, started here in case nothing has asked for them yet. Wine's
# winepulse talks to pipewire-pulse. --no-block: a unit that hangs never holds the session; the wait for pulse's
# socket below says whether sound is there.
systemctl --user import-environment XDG_RUNTIME_DIR XDG_SESSION_TYPE XDG_CURRENT_DESKTOP 2>/dev/null || true
systemctl --user start --no-block pipewire.socket pipewire-pulse.socket pipewire.service wireplumber.service \
  pipewire-pulse.service || printf 'session: PipeWire did not start (systemctl --user); the game will have no sound\n'
for _ in $(seq 50); do
  [[ -S "$XDG_RUNTIME_DIR/pulse/native" ]] && break
  sleep 0.1
done
[[ -S "$XDG_RUNTIME_DIR/pulse/native" ]] || printf 'session: no %s/pulse/native; the game will have no sound\n' "$XDG_RUNTIME_DIR"

printf 'session: LARP_CARD_BUDGET=%s\nsession: gamescope %s\n' "${LARP_CARD_BUDGET:-}" "${args[*]}"
exec gamescope "${args[@]}"
