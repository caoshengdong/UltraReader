# UltraReader contribution server

Readers who had a model find the people, events, places and things of a book can give what was found to others through this server. Others with the same book get it without asking a model again.

It is one program that keeps files in one folder. It has no accounts, no database server and no outside services. UltraReader has no server address built in: nothing is sent anywhere until the reader enters one.

## What is sent and kept

- Sent: title, author and fingerprint of the book, the name of the model, and the names, other names, short descriptions, relations and places (chapter number and position) of what was found.
- Not sent: the text of the book, quotations, notes, highlights, reading records, keys.
- The server checks the size and shape of what arrives, refuses what is too long or holds quotations, and keeps one JSON file for each contribution in `ULTRA_DATA`.
- Whoever gives something gets a secret to take it back with. The server keeps only its SHA-256. Taking back deletes the file. UltraReader makes the secret itself and sends only the hash, so that it can take something back even if the answer got lost. Of a contribution you reject only title, author and time stay, so that you need not look at the same one again; if its giver takes it back, title and author go too.
- Addresses of senders are held in memory for an hour, to limit how much one of them gives. After that a number made from the address stands for it, which means nothing once the program is started anew: one sender has at most an eighth of the room, or of the places for what waits. Neither is written anywhere. A proxy in front of it may keep its own log.
- Contributions are public domain under [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). The app says so before anything is sent.

## Try it on this computer

```sh
cd server
ULTRA_OPEN=1 cargo run --release
```

Then open a book in UltraReader, its knowledge graph, `Contribute and get…`, and enter `http://127.0.0.1:8787`.

`ULTRA_OPEN=1` hands out what comes in at once. Leave it out on a server others can reach: then a contribution waits until you accept it.

## Settings

| Variable | Default | |
| --- | --- | --- |
| `ULTRA_LISTEN` | `127.0.0.1:8787` | Address and port |
| `ULTRA_DATA` | `contributions` | Folder for what was given |
| `ULTRA_ADMIN_TOKEN` | none | Needed to look at, accept and reject contributions |
| `ULTRA_OPEN` | `0` | `1` hands out contributions without review |
| `ULTRA_BEHIND_PROXY` | `0` | `1` takes the sender's address from `X-Forwarded-For`. Only behind a proxy that writes this header itself |
| `ULTRA_HOURLY` | `30` | Contributions one address may give in an hour. With IPv6, one network (/56) |
| `ULTRA_ROOM_MB` | `1024` | Megabytes all contributions may take. After that nothing more is taken in |
| `ULTRA_PENDING` | `500` | Contributions that may wait for you |

## Run it for others

The server speaks plain HTTP. Put it behind a proxy that does HTTPS and lets go of connections that send nothing, for example Caddy. Accepted contributions are held in memory, so give it a few times the room you allow them.

```
graph.example.org {
    reverse_proxy 127.0.0.1:8787
}
```

```sh
export ULTRA_ADMIN_TOKEN="$(openssl rand -hex 32)"   # keep it
ULTRA_BEHIND_PROXY=1 ULTRA_DATA=/var/lib/ultra-reader ./ultra-reader-server
```

There is a `Dockerfile`. Build it from the top folder of the repository, because the server uses `crates/ultra-ontology`:

```sh
docker build -f server/Dockerfile -t ultra-reader-server .
docker run -p 127.0.0.1:8787:8787 -v ultra-reader:/data -e ULTRA_ADMIN_TOKEN -e ULTRA_BEHIND_PROXY=1 ultra-reader-server
```

To back it up, copy the folder `ULTRA_DATA`. To move it, copy the folder to the new place.

## Look at what was given

Open `/review` on your server, for example `https://graph.example.org/review`, and enter the value of `ULTRA_ADMIN_TOKEN`. There you see what waits, accept or reject it, and end the handing out of something you accepted before. The page is in English and Chinese and keeps the token only until it is closed or reloaded.

The same without the page:

```sh
server=https://graph.example.org
auth="Authorization: Bearer $ULTRA_ADMIN_TOKEN"

curl -H "$auth" $server/v1/contributions              # what waits, or with ?state=accepted what is handed out
curl -H "$auth" $server/v1/contributions/ID           # one of them
curl -H "$auth" -X POST $server/v1/contributions/ID/accept
curl -H "$auth" -X POST $server/v1/contributions/ID/reject
```

Look for insults, advertising, claims about living people, and long passages copied from a book that is still in copyright.

## For other programs

| | |
| --- | --- |
| `GET /v1/health` | Whether it runs |
| `GET /v1/books?query=` | Books it knows of |
| `GET /v1/books/{key}?file=` | Everything known of a book, joined from all accepted contributions. With `file`, the fingerprint of an edition, only places that suit it are included |
| `GET /v1/entities?query=` | Someone or something, across all books |
| `POST /v1/contributions` | Give: the answer has `id` and `secret`. With the header `X-Secret-SHA256`, the hash of a secret of your own in hexadecimal, that one counts and none is sent |
| `POST /v1/contributions/{id}/withdraw` | Take back, with `{"secret": "…"}` |
