# Local ddc-macos patches

This is [ddc-macos 0.2.2](https://crates.io/crates/ddc-macos/0.2.2) with its original MIT license. The application and ddc-hi both resolve this copy through Cargo's patch mechanism.

- Intel IOKit requests pass pointers to the byte buffers and honor the returned reply length. Ambiguous framebuffer matches are skipped.
- CoreDisplay dictionary lookup handles an unavailable dictionary. The DDC parser rejects truncated length fields.
- The Apple Silicon path owns the returned Core Foundation service and uses a writable buffer for the reply. The parent IORegistry handle is released after the lookup.
