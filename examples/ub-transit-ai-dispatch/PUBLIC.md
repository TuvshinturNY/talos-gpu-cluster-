# Put the dashboard on the internet

The `overlays/public` overlay makes the dashboard read-only and publishes it through a Cloudflare Tunnel. The tunnel
only makes outgoing connections, so **no router port is opened** and the home address stays hidden.

```
visitor ──HTTPS──▶ Cloudflare ◀──outgoing tunnel── cloudflared pod ──▶ ub-transit-sim (read-only)
```

Never forward these on a router or add them to the tunnel: Ollama (11434), the Kubernetes API (6443), the Talos API
(50000), PostgreSQL (5432), or node port 30080.

## What visitors can do

They can watch. Restart, jam and speed requests get HTTP 403. The model is called by the simulation clock, not by
visitors, so traffic does not load the GPU. API errors contain no internal addresses. All data is simulated.

## Set up

You need a domain whose DNS is managed by Cloudflare.

1. **Create the tunnel.** In the Cloudflare Zero Trust dashboard, create a tunnel of type Cloudflared. Copy only the
   token from the command it shows; don't run that command.
2. **Store the token** in the cluster. It gives whoever has it the right to run this tunnel, so keep it out of chat,
   screenshots and git. In PowerShell:
   ```powershell
   $t = Read-Host "Tunnel token" -AsSecureString
   $p = [Net.NetworkCredential]::new("", $t).Password
   kubectl -n ub-transit-demo create secret generic cloudflared-token --from-literal=token=$p
   Remove-Variable t, p
   ```
3. **Protect it while testing.** In Zero Trust, add an Access application for the hostname that lets in only your own
   email address. Do this before step 4, so the page is never open by accident.
4. **Add one public hostname** to the tunnel, for example `buses.example.com`, with the service
   `http://ub-transit-sim.ub-transit-demo.svc.cluster.local:80`. Add nothing else.
5. **Deploy** (set `OLLAMA_URL` in `overlays/external-ollama` first):
   ```sh
   kubectl apply -k examples/ub-transit-ai-dispatch/overlays/public/
   kubectl -n ub-transit-demo rollout status deployment/cloudflared
   ```
6. **Cache and rate limit** the hostname in Cloudflare:
   - Cache Rule: for `/api/state` and `/api/corridor`, "Eligible for cache" and respect origin cache headers. The app
     allows shared caches one second, so many viewers cost about as much as one.
   - Rate limiting rule: about 300 requests per 10 seconds per IP address. One open page makes about 10.
7. **Check from a phone on mobile data**, then remove the Access application to go public.

```sh
curl -s -o /dev/null -w "%{http_code}\n" -X POST https://buses.example.com/api/reset   # must print 403
```

## Short demo without a domain

A quick tunnel needs no domain and no account. On any computer that can open the dashboard:

```sh
cloudflared tunnel --url http://<node-ip>:30080
```

It prints a random `https://….trycloudflare.com` address. **It is public at once,** to anyone who has the link: there is
no Access login, cache rule or rate limit. The address changes on every start and ends with Ctrl+C. Cloudflare offers
it for testing only, without an uptime promise. Use it only with `ALLOW_CONTROLS=false`, and only while you watch it.

## Switch it off

```sh
kubectl -n ub-transit-demo scale deployment/cloudflared --replicas=0
```

If the token may have leaked, refresh it in the Cloudflare dashboard and recreate the Secret.

## Limits

- The page is offline whenever the PC, the VM or the home connection is down.
- Flannel does not enforce NetworkPolicy, so the tunnel pod could reach other services if someone added a route in
  Cloudflare. Protect that Cloudflare account with two-factor authentication.
- Map tiles come from OpenStreetMap's shared servers, meant for light use. For heavy traffic use a tile provider.
