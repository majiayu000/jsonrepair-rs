#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

usage() {
  cat <<'EOF'
Usage:
  scripts/opt_round.sh --baseline <name> [options]

Runs one optimization validation round:
1) cargo fmt
2) cargo check --all-targets
3) cargo clippy --all-targets --all-features -- -D warnings
4) cargo test --all-targets
5) cargo bench --bench benchmark -- --baseline <name> (re-run on detected regressions)
6) Aggregate Criterion change estimates and gate pass/fail

Options:
  --baseline <name>           Criterion baseline to compare against (required)
  --require-all-improved      Fail unless every benchmark is statistically improved
  --eps <float>               Finite, non-negative noise epsilon for significance checks (default: 0)
  --reruns-on-regression <n>  Extra benchmark reruns after a regressed first pass (default: 2)
  --save-report               Write markdown report under .omx/reports (default: on)
  --no-save-report            Do not write markdown report
  --skip-checks               Skip fmt/check/clippy/test and run bench+gate only
  --help                      Show this help

Exit codes:
  0  Gate passed
  2  Gate failed (regression or not all improved in strict mode)
  3  Missing or invalid benchmark artifacts
  4  Benchmark environment unstable or already in use; result inconclusive
EOF
}

BASELINE=""
REQUIRE_ALL_IMPROVED=0
EPS="0"
RERUNS_ON_REGRESSION=2
SAVE_REPORT=1
SKIP_CHECKS=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --baseline)
      BASELINE="${2:-}"
      shift 2
      ;;
    --require-all-improved)
      REQUIRE_ALL_IMPROVED=1
      shift
      ;;
    --eps)
      EPS="${2:-}"
      shift 2
      ;;
    --reruns-on-regression)
      RERUNS_ON_REGRESSION="${2:-}"
      shift 2
      ;;
    --save-report)
      SAVE_REPORT=1
      shift
      ;;
    --no-save-report)
      SAVE_REPORT=0
      shift
      ;;
    --skip-checks)
      SKIP_CHECKS=1
      shift
      ;;
    --help|-h)
      usage
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      usage >&2
      exit 1
      ;;
  esac
done

if [[ -z "$BASELINE" ]]; then
  echo "Error: --baseline is required" >&2
  usage >&2
  exit 1
fi

if ! command -v jq >/dev/null 2>&1; then
  echo "Error: jq is required but not found in PATH" >&2
  exit 3
fi

# Normalize the threshold before passing it to awk: a nonnumeric -v value
# can switch comparisons to string ordering and hide real regressions.
if ! EPS="$(jq -ner --arg raw "$EPS" '$raw | tonumber? | select(isfinite and . >= 0)')"; then
  echo "Error: --eps must be a finite, non-negative number" >&2
  exit 1
fi

# Strip padding before Bash arithmetic so counts such as 08 and 010 stay decimal.
if [[ "$RERUNS_ON_REGRESSION" =~ ^0*([1-9][0-9]*|0)$ ]]; then
  RERUNS_ON_REGRESSION="${BASH_REMATCH[1]}"
else
  echo "Error: --reruns-on-regression must be a non-negative integer" >&2
  exit 1
fi

# Criterion 0.5 honors its own output directory, then Cargo's target.
# Give the benchmark and the gate the same directory for every pass.
if [[ -n "${CRITERION_HOME+x}" ]]; then
  criterion_dir="${CRITERION_HOME:-.}"
elif [[ -n "${CARGO_TARGET_DIR+x}" ]]; then
  criterion_dir="${CARGO_TARGET_DIR:-.}/criterion"
else
  if ! target_dir="$(cargo metadata --format-version 1 --no-deps |
      jq -er '.target_directory | select(type == "string" and length > 0)')"; then
    echo "Error: cannot determine Cargo target directory for Criterion estimates" >&2
    exit 3
  fi
  criterion_dir="$target_dir/criterion"
fi
export CRITERION_HOME="$criterion_dir"

BENCH_NAMES=(
  valid_small
  broken_small
  valid_large_1k
  broken_large_1k
  nested_100
  comments_100
  string_escapes_200
)

# Criterion writes the current sample to new/ before loading its reference.
# The gate also stages change/estimates.json. Neither is a stable baseline.
for bench in "${BENCH_NAMES[@]}"; do
  bench_dir="$criterion_dir/$bench"
  reference="$bench_dir/$BASELINE"
  [[ "$BASELINE" != /* ]] || reference="$BASELINE"
  if [[ "$BASELINE" == new || "$BASELINE" == change ||
        "$reference" -ef "$bench_dir/new" || "$reference" -ef "$bench_dir/change" ]]; then
    echo "Error: --baseline must name a saved baseline outside Criterion's new and change directories" >&2
    exit 1
  fi
done

# Criterion writes every comparison into the same <bench>/change paths.
# Hold one reservation across staging, all reruns, the control and rollback.
# mkdir is atomic and also works on macOS without a flock utility.
gate_lock="$criterion_dir/.opt-round.lock"
mkdir -p -- "$criterion_dir"
if ! mkdir -- "$gate_lock" 2>/dev/null; then
  if [[ -d "$gate_lock" ]]; then
    echo "Error: Criterion directory is in use: $criterion_dir (lock: $gate_lock)" >&2
    exit 4
  fi
  echo "Error: cannot reserve Criterion directory: $criterion_dir" >&2
  exit 3
fi
trap 'rmdir -- "$gate_lock"' EXIT
# Bash defers trapped signals until a foreground command finishes. Without
# these handlers, TERM to the gate alone can drop the lock while Cargo runs.
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM

if [[ "$SKIP_CHECKS" -eq 0 ]]; then
  echo "[opt-round] Running fmt/check/clippy/test..."
  cargo fmt
  cargo check --all-targets
  cargo clippy --all-targets --all-features -- -D warnings
  cargo test --all-targets
else
  echo "[opt-round] Skipping fmt/check/clippy/test (--skip-checks)"
fi

timestamp="$(date '+%Y%m%d-%H%M%S')"
report_dir="$ROOT_DIR/.omx/reports"
report_path="$report_dir/opt-round-$timestamp.md"
if [[ "$SAVE_REPORT" -eq 1 ]]; then
  mkdir -p "$report_dir"
fi

run_report_sections=()
bench_improved_runs=()
bench_regressed_runs=()
bench_unchanged_runs=()
bench_last_point_pct=()
bench_last_ci_pct=()
total_bench_runs=0
initial_regressions=0

reset_series_state() {
  run_report_sections=()
  bench_improved_runs=()
  bench_regressed_runs=()
  bench_unchanged_runs=()
  bench_last_point_pct=()
  bench_last_ci_pct=()
  total_bench_runs=0

  for idx in "${!BENCH_NAMES[@]}"; do
    bench_improved_runs[$idx]=0
    bench_regressed_runs[$idx]=0
    bench_unchanged_runs[$idx]=0
    bench_last_point_pct[$idx]=""
    bench_last_ci_pct[$idx]=""
  done
}

reset_series_state

classify_change() {
  local lower="$1"
  local upper="$2"
  awk -v lo="$lower" -v hi="$upper" -v eps="$EPS" 'BEGIN {
    if (lo > eps) print "regressed";
    else if (hi < -eps) print "improved";
    else print "unchanged";
  }'
}

# Criterion reuses <bench>/change across comparisons. A successful command
# that omits a case must not leave its previous estimate eligible to vote.
run_fresh_comparison() (
  # The caller captures verified rows in a command substitution, where Bash
  # normally clears errexit. Any staging or Cargo failure must still roll back.
  set -e
  # Bash 3.2 unwinds function locals before the EXIT trap runs. Keep the
  # rollback state in this subshell so the trap can still restore the files.
  refresh_started=0
  mkdir -p -- "$criterion_dir"
  previous="$(mktemp -d "$criterion_dir/.opt-round.XXXXXXXX")"
  restore_previous() {
    local status=$? saved
    if [[ "$status" -ne 0 && "$refresh_started" -eq 1 ]]; then
      # Staging completed, so any estimates at these paths came from the
      # incomplete pass. Restore both the old bytes and previously absent cases.
      for bench in "${BENCH_NAMES[@]}"; do
        file="$criterion_dir/$bench/change/estimates.json"
        if [[ -f "$file" ]]; then
          rm -f -- "$file"
        fi
      done
    fi
    for saved in "$previous"/*.json; do
      [[ -f "$saved" ]] || continue
      bench="${saved##*/}"
      file="$criterion_dir/${bench%.json}/change/estimates.json"
      if [[ -e "$file" ]]; then
        rm -f -- "$saved"  # Criterion wrote a replacement.
      else
        mkdir -p -- "${file%/*}"
        mv -- "$saved" "$file"
      fi
    done
    rmdir -- "$previous"
  }
  trap restore_previous EXIT
  for bench in "${BENCH_NAMES[@]}"; do
    file="$criterion_dir/$bench/change/estimates.json"
    if [[ -f "$file" ]]; then
      mv -- "$file" "$previous/$bench.json"
    fi
  done

  refresh_started=1
  cargo bench --bench benchmark -- --baseline "$SERIES_BASELINE" >&3
  for bench in "${BENCH_NAMES[@]}"; do
    file="$criterion_dir/$bench/change/estimates.json"
    if [[ ! -f "$file" ]]; then
      echo "Error: missing current Criterion change estimates: $file" >&2
      exit 3
    fi
    # Validate while the previous set can still be restored. Emit one row per
    # benchmark so the vote uses the same values without reopening the files.
    if ! jq -ers '
      select(length == 1) | .[0].mean
      | [.point_estimate, .confidence_interval.lower_bound, .confidence_interval.upper_bound]
      | select(all(.[]; type == "number" and isfinite) and .[1] <= .[2])
      | @tsv
    ' "$file"; then
      echo "Error: invalid Criterion change estimates: $file" >&2
      exit 3
    fi
  done
)

run_bench_pass() {
  local run_number="$1"
  local run_improved=0
  local run_regressed=0
  local run_unchanged=0
  local run_rows=()

  echo "[opt-round] Running $SERIES_NAME pass $run_number against baseline: $SERIES_BASELINE"
  local validated
  # Preserve Cargo's normal stdout on fd 3; capture only validated TSV rows.
  { validated="$(run_fresh_comparison)"; } 3>&1

  for idx in "${!BENCH_NAMES[@]}"; do
    bench="${BENCH_NAMES[$idx]}"
    IFS=$'\t' read -r point lower upper
    classification="$(classify_change "$lower" "$upper")"

    case "$classification" in
      improved)
        ((run_improved+=1))
        ((bench_improved_runs[$idx]+=1))
        ;;
      regressed)
        ((run_regressed+=1))
        ((bench_regressed_runs[$idx]+=1))
        ;;
      unchanged)
        ((run_unchanged+=1))
        ((bench_unchanged_runs[$idx]+=1))
        ;;
    esac

    point_pct="$(awk -v p="$point" 'BEGIN { printf "%.3f%%", p * 100 }')"
    lo_pct="$(awk -v p="$lower" 'BEGIN { printf "%.3f%%", p * 100 }')"
    hi_pct="$(awk -v p="$upper" 'BEGIN { printf "%.3f%%", p * 100 }')"
    bench_last_point_pct[$idx]="$point_pct"
    bench_last_ci_pct[$idx]="[$lo_pct, $hi_pct]"
    run_rows+=("| $bench | $classification | $point_pct | [$lo_pct, $hi_pct] |")
  done <<< "$validated"

  run_report_sections+=("### $SERIES_NAME Pass $run_number")
  run_report_sections+=("")
  run_report_sections+=("| Benchmark | Status | Mean point estimate | Mean CI |")
  run_report_sections+=("| --- | --- | --- | --- |")
  for row in "${run_rows[@]}"; do
    run_report_sections+=("$row")
  done
  run_report_sections+=("")

  total_bench_runs=$((total_bench_runs + 1))
  CURRENT_RUN_IMPROVED="$run_improved"
  CURRENT_RUN_REGRESSED="$run_regressed"
  CURRENT_RUN_UNCHANGED="$run_unchanged"
}

finalize_series() {
  improved_count=0
  regressed_count=0
  unchanged_count=0
  rows=()

  for idx in "${!BENCH_NAMES[@]}"; do
    bench="${BENCH_NAMES[$idx]}"
    improved_runs="${bench_improved_runs[$idx]}"
    regressed_runs="${bench_regressed_runs[$idx]}"
    unchanged_runs="${bench_unchanged_runs[$idx]}"

    if (( regressed_runs * 2 > total_bench_runs )); then
      classification="regressed"
      ((regressed_count+=1))
    elif (( improved_runs * 2 > total_bench_runs )); then
      classification="improved"
      ((improved_count+=1))
    else
      classification="unchanged"
      ((unchanged_count+=1))
    fi

    rows+=("| $bench | $classification | ${improved_runs}/${regressed_runs}/${unchanged_runs} | ${bench_last_point_pct[$idx]} | ${bench_last_ci_pct[$idx]} |")
  done
}

run_bench_series() {
  reset_series_state
  run_bench_pass 1
  initial_regressions="$CURRENT_RUN_REGRESSED"
  initial_non_unchanged=$((CURRENT_RUN_IMPROVED + CURRENT_RUN_REGRESSED))

  rerun_needed="$initial_regressions"
  rerun_reason="regressions"
  if [[ "${SERIES_RERUN_ON_NON_UNCHANGED:-0}" -eq 1 ]]; then
    rerun_needed="$initial_non_unchanged"
    rerun_reason="non-unchanged results"
  fi

  if [[ "$rerun_needed" -gt 0 && "$RERUNS_ON_REGRESSION" -gt 0 ]]; then
    echo "[opt-round] Detected $rerun_reason on $SERIES_NAME pass 1; running $RERUNS_ON_REGRESSION additional pass(es) to filter benchmark noise"
    rerun=0
    while [[ "$rerun" -lt "$RERUNS_ON_REGRESSION" ]]; do
      rerun=$((rerun + 1))
      run_bench_pass "$((rerun + 1))"
    done
  fi

  finalize_series
}

SERIES_NAME="Baseline Comparison"
SERIES_BASELINE="$BASELINE"
SERIES_RERUN_ON_NON_UNCHANGED=0
run_bench_series

primary_improved_count="$improved_count"
primary_regressed_count="$regressed_count"
primary_unchanged_count="$unchanged_count"
primary_total_bench_runs="$total_bench_runs"
primary_rows=("${rows[@]}")
primary_run_report_sections=("${run_report_sections[@]}")

control_enabled=0
control_improved_count=0
control_regressed_count=0
control_unchanged_count=0
control_total_bench_runs=0
control_rows=()
control_run_report_sections=()
control_baseline=""

gate_pass=1
gate_exit_code=0
gate_reason="no statistically significant regressions"

if [[ "$primary_regressed_count" -gt 0 ]]; then
  control_enabled=1
  control_baseline="control-$timestamp"
  echo "[opt-round] Running control self-check with fresh baseline: $control_baseline"
  cargo bench --bench benchmark -- --save-baseline "$control_baseline"

  SERIES_NAME="Control Self-Check"
  SERIES_BASELINE="$control_baseline"
  SERIES_RERUN_ON_NON_UNCHANGED=1
  run_bench_series

  control_improved_count="$improved_count"
  control_regressed_count="$regressed_count"
  control_unchanged_count="$unchanged_count"
  control_total_bench_runs="$total_bench_runs"
  control_rows=("${rows[@]}")
  control_run_report_sections=("${run_report_sections[@]}")

  if [[ $((control_improved_count + control_regressed_count)) -gt 0 ]]; then
    gate_pass=0
    gate_exit_code=4
    gate_reason="benchmark environment unstable: fresh control baseline still produced $((control_improved_count + control_regressed_count)) stable non-unchanged benchmark(s) across $control_total_bench_runs pass(es)"
  else
    gate_pass=0
    gate_exit_code=2
    gate_reason="detected $primary_regressed_count stable regression(s) across $primary_total_bench_runs benchmark pass(es)"
  fi
elif [[ "$REQUIRE_ALL_IMPROVED" -eq 1 && "$primary_unchanged_count" -gt 0 ]]; then
  gate_pass=0
  gate_exit_code=2
  gate_reason="strict mode requires all stable improvements, but $primary_unchanged_count benchmark(s) are unchanged across $primary_total_bench_runs benchmark pass(es)"
elif [[ "$primary_total_bench_runs" -gt 1 ]]; then
  gate_reason="no stable regressions across $primary_total_bench_runs benchmark pass(es)"
fi

echo "[opt-round] Summary:"
echo "  benchmark passes: $primary_total_bench_runs"
echo "  improved : $primary_improved_count"
echo "  regressed: $primary_regressed_count"
echo "  unchanged: $primary_unchanged_count"
if [[ "$control_enabled" -eq 1 ]]; then
  echo "  control benchmark passes: $control_total_bench_runs"
  echo "  control stable non-unchanged: $((control_improved_count + control_regressed_count))"
fi
echo "  gate     : $([[ "$gate_pass" -eq 1 ]] && echo PASS || echo FAIL) ($gate_reason)"

if [[ "$SAVE_REPORT" -eq 1 ]]; then
  # Independent Criterion directories can still share this report directory.
  # Reserve a fresh name atomically, retaining the old name when it is free.
  report_index=0
  while [[ -e "$report_path" || -L "$report_path" ]] ||
      ! (set -C; : > "$report_path") 2>/dev/null; do
    if [[ ! -e "$report_path" && ! -L "$report_path" ]]; then
      echo "Error: cannot create optimization report: $report_path" >&2
      exit 1
    fi
    report_index=$((report_index + 1))
    report_path="$report_dir/opt-round-$timestamp-$report_index.md"
  done
  {
    echo "# Optimization Round Report"
    echo
    echo "- Timestamp: $timestamp"
    echo "- Baseline: \`$BASELINE\`"
    echo "- Epsilon: \`$EPS\`"
    echo "- Strict mode: \`$REQUIRE_ALL_IMPROVED\`"
    echo "- Reruns on regression: \`$RERUNS_ON_REGRESSION\`"
    echo "- Benchmark passes executed: \`$primary_total_bench_runs\`"
    if [[ "$control_enabled" -eq 1 ]]; then
      echo "- Control baseline: \`$control_baseline\`"
      echo "- Control benchmark passes executed: \`$control_total_bench_runs\`"
    fi
    echo
    echo "## Result"
    echo
    echo "- Gate: **$([[ "$gate_pass" -eq 1 ]] && echo PASS || echo FAIL)**"
    echo "- Reason: $gate_reason"
    echo
    echo "## Stable Benchmark Changes"
    echo
    echo "| Benchmark | Stable status | Run votes (I/R/U) | Last mean point estimate | Last mean CI |"
    echo "| --- | --- | --- | --- | --- |"
    printf '%s\n' "${primary_rows[@]}"
    if [[ "$control_enabled" -eq 1 ]]; then
      echo
      echo "## Control Self-Check"
      echo
      echo "| Benchmark | Stable status | Run votes (I/R/U) | Last mean point estimate | Last mean CI |"
      echo "| --- | --- | --- | --- | --- |"
      printf '%s\n' "${control_rows[@]}"
    fi
    if [[ "${#primary_run_report_sections[@]}" -gt 0 || "${#control_run_report_sections[@]}" -gt 0 ]]; then
      echo
      echo "## Per-Pass Benchmark Details"
      echo
      if [[ "${#primary_run_report_sections[@]}" -gt 0 ]]; then
        printf '%s\n' "${primary_run_report_sections[@]}"
      fi
      if [[ "${#control_run_report_sections[@]}" -gt 0 ]]; then
        printf '%s\n' "${control_run_report_sections[@]}"
      fi
    fi
  } > "$report_path"
  echo "[opt-round] Report written: $report_path"
fi

if [[ "$gate_pass" -eq 1 ]]; then
  exit 0
fi
exit "$gate_exit_code"
