#!/usr/bin/env bash
# run.sh <bench-exe> <out.jsonl> [повторов]
exe="$1"; out="$2"; reps="${3:-5}"
: > "$out"
for r in $(seq 1 "$reps"); do
  for s in draw_top draw_bottom draw_bracket idle_big idle_lsp type_big_bottom type_unicode move_unicode tree_build tree_scroll job_output idle_messages parts_highlight parts_line parts_unicode parts_fs; do
    "$exe" "$s" 2>/dev/null >> "$out"
  done
done
