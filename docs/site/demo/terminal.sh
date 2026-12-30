#!/bin/sh
# The hero's terminal: the test that fails on the shop's wrong total. Text only, nothing is run.
g='\033[38;2;98;237;212m' r='\033[38;2;255;125;146m' d='\033[38;2;160;190;195m' n='\033[0m'
printf "\n ${g}\$${n} npm test order-total\n\n ${g}✓${d} adds up the items\n ${g}✓${d} adds the shipping\n ${r}✗${n} takes off the discount\n   ${r}expected 58.00, got 64.00${n}\n\033[?25l"
exec sleep 86400
