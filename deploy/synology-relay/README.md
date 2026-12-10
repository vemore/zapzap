# Synology relay (reference copy)

The nginx container between DSM's Web Station and the NAS's `zapzap-proxy`
(`.llmwiki/Edge.md`). **This copy is a reference: no script deploys it. The copy that runs is
the one on the Synology**, in the Container Manager project `zapzap_proxy` at
`/volume1/docker/zapzap_proxy` (`compose.yaml`, `nginx.conf`).

To change it: edit the file on the Synology with File Station (there is no SSH to the
Synology), restart the container from Container Manager, run the check of
`.llmwiki/Edge.md` § The check, then copy the change here in the same pull request as the
wiki.

`Host $host` matters: without it the backend sees `Host: 192.168.1.147`, counts the old
domain's 2 hops on the new domain and keys guests on a Cloudflare edge address.
