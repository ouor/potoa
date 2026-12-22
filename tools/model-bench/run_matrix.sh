#!/usr/bin/env bash
# Accuracy runs go side by side; speed and memory runs go one at a time on an otherwise idle GPU.
# Usage: run_matrix.sh accuracy|speed   (from the repository root)
set -u
M=.local/models; P=.local/photos/coco; O=.local/spike; mkdir -p "$O"
run() { # name runtime model lang ubatch side limit port
  python tools/model-bench/bench.py --server ".local/bin/llama-$2/llama-server.exe" --model "$M/$3.gguf" \
    --mmproj "$M/mmproj-d1-2B-Q8_0.gguf" --photos "$P" --labels "$P/labels.json" --out "$O/$1.json" \
    --lang "$4" --ubatch "$5" --side "$6" --limit "$7" --port "$8" >"$O/$1.txt" 2>&1
  grep -a '^{' "$O/$1.txt" || { echo "$1 failed"; tail -n 3 "$O/$1.txt"; }
}
case "$1" in
  accuracy)
    run acc-q4-ko cuda d1-2B-Q4_K_M ko 2048 1024 0 9961 &
    run acc-q8-ko cuda d1-2B-Q8_0 ko 2048 1024 0 9962 &
    run acc-q4-en cuda d1-2B-Q4_K_M en 2048 1024 0 9963 &
    run acc-q4-ko-small cuda d1-2B-Q4_K_M ko 1024 640 0 9964 &
    wait ;;
  speed)
    run spd-cuda-q4-1024 cuda d1-2B-Q4_K_M ko 2048 1024 25 9971
    run spd-vulkan-q4-1024 vulkan d1-2B-Q4_K_M ko 2048 1024 25 9972
    run spd-cuda-q4-640 cuda d1-2B-Q4_K_M ko 1024 640 25 9973
    run spd-vulkan-q4-640 vulkan d1-2B-Q4_K_M ko 1024 640 25 9974
    run spd-cuda-q8-1024 cuda d1-2B-Q8_0 ko 2048 1024 25 9975 ;;
esac
