#!/bin/zsh
set -e
cd "${0:A:h}"
if [[ ! -x Plettro.app/Contents/MacOS/plettro ]]; then ./package.sh; fi
open Plettro.app
