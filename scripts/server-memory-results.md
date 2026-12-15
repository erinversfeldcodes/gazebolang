# Server memory measurement, local run (ticket #108)

Local run on an Apple M4 Pro Mac (24 GiB), Docker Desktop 29.2.1, Docker VM Ubuntu 24.04 (kernel 6.8, 6 CPUs, 11.7 GiB, cgroup v2, linux/arm64). Not the Fly preview (shared-cpu-2x, 512 MB, x86_64). `web` ran in a container with `--memory 512m --memory-swap 512m`. Regenerate with `scripts/server-memory.sh --levers` (rows a to f) and `scripts/server-memory.sh --label g-mimalloc --image <image built from the experimental commit>`.

Columns are MB. The VmRSS, RssAnon, RssFile and VmHWM columns are the `web` process's `/proc/<pid>/status`. "cgroup now/peak" is the container's cgroup v2 `memory.current` and `memory.peak`, which is what the 512 MB limit is enforced against. "MemAvailable" is the Docker VM's, 11 GiB, so it says nothing about the container's headroom. Rows for "after e2e suite" are read after the suite ends, and after an OOM kill and restart they describe the restarted process (restarts=1 in the state row). Peak during the suite is the "highest VmRSS sampled" row (sampled every 2 s) and the cgroup peak.

| label | phase | VmRSS MB | RssAnon MB | RssFile MB | VmHWM MB | cgroup now MB | cgroup peak MB | MemAvailable MB (VM) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| a-baseline | booted (health ok) | 19.1 | 2.0 | 17.1 | 37.4 | 4.0 | 22.5 | 11097.6 |
| a-baseline | idle 20s after boot | 19.1 | 2.0 | 17.1 | 37.4 | 4.0 | 22.5 | 11163.9 |
| a-baseline | after burst of 4 (HTTP: 200 200 200 200, 2/2 accounts made) | 76.7 | 59.5 | 17.2 | 76.7 | 61.8 | 62.9 | 11090.3 |
| a-baseline | after 1 image upload + thumbnail (HTTP 303) | 104.5 | 86.1 | 18.4 | 104.5 | 88.5 | 89.8 | 11079.7 |
| a-baseline | after 10 more bursts (last HTTP: 200 200 200 200, 2/2 accounts made) | 389.9 | 371.6 | 18.4 | 389.9 | 374.2 | 375.3 | 10756.7 |
| a-baseline | after e2e suite, 2 workers | 242.1 | 219.0 | 23.1 | 412.1 | 222.0 | 394.4 | 10884.8 |
| a-baseline | suite: highest VmRSS sampled (every 2s) | 412.7 | | | | 392.8 | | 10754.5 |
| a-baseline | suite: lowest VM MemAvailable sampled | 412.7 | | | | 393.2 | | 10733.4 |
| a-baseline | container state at the end | OOMKilled/restarts/running/exit: false restarts=1 running=true exit=0 | | | | | | |
| a-baseline | e2e suite result |  3 failed; 3 flaky; 121 passed (2.3m); | | | | | | |
| b-arena2 | booted (health ok) | 19.1 | 1.9 | 17.1 | 37.4 | 4.0 | 22.6 | 11109.6 |
| b-arena2 | idle 20s after boot | 19.1 | 1.9 | 17.1 | 37.4 | 3.8 | 22.6 | 11149.0 |
| b-arena2 | after burst of 4 (HTTP: 200 200 200 200, 2/2 accounts made) | 95.5 | 78.3 | 17.2 | 95.5 | 80.6 | 82.2 | 11068.7 |
| b-arena2 | after 1 image upload + thumbnail (HTTP 303) | 115.8 | 97.4 | 18.4 | 115.8 | 99.6 | 101.1 | 11057.0 |
| b-arena2 | after 10 more bursts (last HTTP: 200 200 200 200, 2/2 accounts made) | 248.9 | 230.5 | 18.4 | 267.4 | 233.2 | 251.5 | 10841.6 |
| b-arena2 | after e2e suite, 2 workers | 255.3 | 232.2 | 23.0 | 255.3 | 234.9 | 236.8 | 10756.4 |
| b-arena2 | suite: highest VmRSS sampled (every 2s) | 462.2 | | | | 442.8 | | 10696.9 |
| b-arena2 | suite: lowest VM MemAvailable sampled | 462.2 | | | | 442.8 | | 10696.9 |
| b-arena2 | container state at the end | OOMKilled/restarts/running/exit: false restarts=1 running=true exit=0 | | | | | | |
| b-arena2 | e2e suite result |  3 failed; 2 flaky; 122 passed (1.7m); | | | | | | |
| c-mmap128k | booted (health ok) | 19.1 | 2.0 | 17.1 | 37.5 | 4.0 | 22.5 | 10990.0 |
| c-mmap128k | idle 20s after boot | 19.1 | 2.0 | 17.1 | 37.5 | 3.9 | 22.5 | 10989.7 |
| c-mmap128k | after burst of 4 (HTTP: 200 200 200 200, 2/2 accounts made) | 19.7 | 2.5 | 17.2 | 38.1 | 5.2 | 23.1 | 10920.4 |
| c-mmap128k | after 1 image upload + thumbnail (HTTP 303) | 21.1 | 2.8 | 18.4 | 38.2 | 4.8 | 23.1 | 10944.9 |
| c-mmap128k | after 10 more bursts (last HTTP: 200 200 200 200, 2/2 accounts made) | 21.5 | 3.1 | 18.4 | 40.1 | 5.2 | 23.8 | 10869.0 |
| c-mmap128k | after e2e suite, 2 workers | 33.6 | 9.4 | 24.2 | 51.8 | 11.9 | 30.5 | 10896.4 |
| c-mmap128k | suite: highest VmRSS sampled (every 2s) | 46.4 | | | | 26.5 | | 10942.5 |
| c-mmap128k | suite: lowest VM MemAvailable sampled | 21.5 | | | | 5.2 | | 10876.1 |
| c-mmap128k | container state at the end | OOMKilled/restarts/running/exit: false restarts=0 running=true exit=0 | | | | | | |
| c-mmap128k | e2e suite result |  3 failed; 124 passed (1.6m); | | | | | | |
| d-trim128k-arena2 | booted (health ok) | 19.1 | 2.0 | 17.1 | 37.6 | 4.3 | 22.4 | 10917.6 |
| d-trim128k-arena2 | idle 20s after boot | 19.1 | 2.0 | 17.1 | 37.6 | 4.0 | 22.4 | 10944.5 |
| d-trim128k-arena2 | after burst of 4 (HTTP: 200 200 200 200, 2/2 accounts made) | 19.6 | 2.4 | 17.2 | 38.1 | 4.4 | 22.7 | 10896.1 |
| d-trim128k-arena2 | after 1 image upload + thumbnail (HTTP 303) | 20.9 | 2.6 | 18.4 | 38.2 | 4.7 | 23.0 | 10896.0 |
| d-trim128k-arena2 | after 10 more bursts (last HTTP: 200 200 200 200, 2/2 accounts made) | 21.2 | 2.8 | 18.4 | 39.9 | 5.1 | 23.4 | 10843.7 |
| d-trim128k-arena2 | after e2e suite, 2 workers | 28.8 | 5.7 | 23.0 | 47.3 | 7.8 | 26.3 | 10908.9 |
| d-trim128k-arena2 | suite: highest VmRSS sampled (every 2s) | 29.0 | | | | 8.2 | | 10924.8 |
| d-trim128k-arena2 | suite: lowest VM MemAvailable sampled | 21.2 | | | | 5.2 | | 10854.4 |
| d-trim128k-arena2 | container state at the end | OOMKilled/restarts/running/exit: false restarts=0 running=true exit=0 | | | | | | |
| d-trim128k-arena2 | e2e suite result |  3 failed; 124 passed (1.8m); | | | | | | |
| e-tokio2 | booted (health ok) | 19.1 | 1.9 | 17.1 | 37.5 | 3.7 | 22.0 | 10921.8 |
| e-tokio2 | idle 20s after boot | 19.1 | 1.9 | 17.1 | 37.5 | 4.0 | 22.0 | 10942.2 |
| e-tokio2 | after burst of 4 (HTTP: 200 200 200 200, 2/2 accounts made) | 95.4 | 78.2 | 17.2 | 95.4 | 80.4 | 81.4 | 10856.5 |
| e-tokio2 | after 1 image upload + thumbnail (HTTP 303) | 103.6 | 85.3 | 18.4 | 103.6 | 87.6 | 88.4 | 10861.1 |
| e-tokio2 | after 10 more bursts (last HTTP: 200 200 200 200, 2/2 accounts made) | 388.8 | 370.4 | 18.4 | 407.3 | 372.9 | 391.6 | 10491.2 |
| e-tokio2 | after e2e suite, 2 workers | 192.5 | 169.4 | 23.1 | 385.4 | 172.2 | 368.6 | 10745.4 |
| e-tokio2 | suite: highest VmRSS sampled (every 2s) | 405.6 | | | | 386.3 | | 10554.2 |
| e-tokio2 | suite: lowest VM MemAvailable sampled | 388.8 | | | | 373.1 | | 10488.6 |
| e-tokio2 | container state at the end | OOMKilled/restarts/running/exit: false restarts=1 running=true exit=0 | | | | | | |
| e-tokio2 | e2e suite result |  8 failed; 4 flaky; 115 passed (4.6m); | | | | | | |
| f-one-worker | booted (health ok) | 19.1 | 2.0 | 17.1 | 37.5 | 4.1 | 22.5 | 10908.1 |
| f-one-worker | idle 20s after boot | 19.1 | 2.0 | 17.1 | 37.5 | 4.0 | 22.5 | 10955.1 |
| f-one-worker | after burst of 4 (HTTP: 200 200 200 200, 2/2 accounts made) | 76.7 | 59.5 | 17.2 | 76.7 | 61.6 | 63.3 | 10866.2 |
| f-one-worker | after 1 image upload + thumbnail (HTTP 303) | 104.1 | 85.8 | 18.4 | 104.1 | 88.0 | 89.2 | 10864.9 |
| f-one-worker | after 10 more bursts (last HTTP: 200 200 200 200, 2/2 accounts made) | 408.5 | 390.1 | 18.4 | 427.0 | 393.0 | 411.2 | 10470.7 |
| f-one-worker | after e2e suite, 1 workers | 352.5 | 329.4 | 23.1 | 408.5 | 332.6 | 391.4 | 10776.8 |
| f-one-worker | suite: highest VmRSS sampled (every 2s) | 477.7 | | | | 458.9 | | 10486.0 |
| f-one-worker | suite: lowest VM MemAvailable sampled | 409.2 | | | | 389.3 | | 10412.5 |
| f-one-worker | container state at the end | OOMKilled/restarts/running/exit: false restarts=1 running=true exit=0 | | | | | | |
| f-one-worker | e2e suite result |  3 failed; 2 flaky; 122 passed (3.6m); | | | | | | |
| g-mimalloc | booted (health ok) | 49.2 | 31.4 | 17.8 | 49.2 | 33.9 | 34.8 | 11076.7 |
| g-mimalloc | idle 20s after boot | 29.6 | 11.8 | 17.8 | 48.9 | 15.5 | 34.8 | 11093.9 |
| g-mimalloc | after burst of 4 (HTTP: 200 200 200 200, 2/2 accounts made) | 58.1 | 40.3 | 17.9 | 58.1 | 44.0 | 44.9 | 11049.6 |
| g-mimalloc | after 1 image upload + thumbnail (HTTP 303) | 95.0 | 76.3 | 18.7 | 95.0 | 80.4 | 82.0 | 11028.3 |
| g-mimalloc | after 10 more bursts (last HTTP: 200 200 200 200, 2/2 accounts made) | 87.9 | 69.1 | 18.7 | 114.8 | 86.0 | 99.7 | 10967.9 |
| g-mimalloc | after e2e suite, 2 workers | 137.3 | 114.1 | 23.2 | 201.2 | 169.4 | 222.5 | 10923.0 |
| g-mimalloc | suite: highest VmRSS sampled (every 2s) | 199.3 | | | | 221.1 | | 10877.2 |
| g-mimalloc | suite: lowest VM MemAvailable sampled | 199.3 | | | | 221.1 | | 10877.2 |
| g-mimalloc | container state at the end | OOMKilled/restarts/running/exit: false restarts=0 running=true exit=0 | | | | | | |
| g-mimalloc | e2e suite result |  3 failed; 124 passed (1.2m); | | | | | | |
