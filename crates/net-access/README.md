# quantlinks-net-access

Scoped third-party access and content delivery primitives for quantlinks.

The crate separates owner-issued, attenuated grants from connection-bound
sessions. It includes stable resource revisions, projected change streams,
pairing transcripts with an owner-compared authenticating string, and an
encrypted object format that can address either a service or a person's
enrolled devices. Transport and daemon composition live outside this crate.
