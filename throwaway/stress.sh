#!/bin/bash
# Throwaway (handoff 018g-2): each named test run many times, failures counted.
label=$1
cargo test -q -p mimlys --all-features --test daemon_lifecycle --no-run || exit 1

repeat() {
    name=$1
    rounds=$2
    failed=0
    ran=0
    for i in $(seq 1 "$rounds"); do
        if cargo test -q -p mimlys --all-features --test daemon_lifecycle -- --exact "$name" > round.log 2>&1; then
            :
        else
            failed=$((failed + 1))
            cp round.log first-failure.log.tmp
            if [ ! -e "first-failure-$label-$name.log" ]; then
                mv first-failure.log.tmp "first-failure-$label-$name.log"
            fi
        fi
        grep -q "1 passed\|1 failed" round.log && ran=$((ran + 1))
    done
    echo "COUNT $label $RUNNER_OS $name: $failed failed of $rounds ($ran ran the test)"
    if [ -e "first-failure-$label-$name.log" ]; then
        echo "-- first failure"
        grep -E "panicked|message|not connected|cannot be used|did not greet" "first-failure-$label-$name.log" | head -12
    fi
}

repeat req_sec_016_the_daemon_refuses_a_peer_of_another_user 300
if [ "$label" = head ]; then
    repeat req_sec_016_a_daemon_that_refused_and_closed_is_did_not_greet 100
    repeat req_sec_016_a_daemon_that_closed_before_it_accepted_is_did_not_greet 100
    repeat req_sec_016_a_client_that_closed_at_once_is_not_warned_of 100
fi
