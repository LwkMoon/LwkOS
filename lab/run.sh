mkdir -p out/lab; export LWK_RING=$PWD/out/lab/ring
(sh scripts/packages.sh --deps shell glass > /tmp/build.log 2>&1) || { grep -nE "^(error|warning: unused)|error:|panicked|FAILED|^test .*FAILED|not ok" -A14 /tmp/build.log | head -260; tail -3 /tmp/build.log; exit 1; }
grep -E "^test result" /tmp/build.log; ls out/lab
