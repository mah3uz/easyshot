# es-whisper

Speech to text on the processor, with whisper.cpp: words with their times, from 16 kHz mono sound.
`engine` does the work, `worker` serves one request in a process of its own, and `client` starts
that process, follows it and ends it. `models` lists the three speech models, downloads one when
asked and deletes it; es-store writes the files.

May depend on: es-model, es-store.

Must not depend on: gpui*, es-ui, any layer-3 crate.

Building it needs cmake, a C++ compiler and libclang. `vendor/whisper-rs-sys` is patched so that
every build uses the same instructions (up to AVX2 on x86-64) and none those of the machine it is
built on.

`tests/speech.opus` is from LibriSpeech (openslr.org/12, CC BY 4.0). The test that uses it runs
only when `EASYSHOT_TEST_WHISPER_MODEL` names a ggml model file.
