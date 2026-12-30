#!/bin/sh
# What types-test.sh's programs run: note which one was asked to open what.
echo "$1 ${2##*/}" >> /tmp/types-test.log
