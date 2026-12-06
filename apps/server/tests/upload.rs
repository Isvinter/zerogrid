//! Uploading, publishing and removing packages over HTTP.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::Write;
use std::net::TcpStream;

use common::{TestServer, V1, V2, as_refs, eventually, manifest, small_files};
use serde_json::json;

fn text(reply: &common::Reply) -> String {
    String::from_utf8_lossy(&reply.body).into_owned()
}

fn put_path(version: &str, name: &str, offset: u64) -> String {
    format!("/api/v1/uploads/mini/{version}/{name}?offset={offset}")
}

#[test]
fn full_upload_and_commit() {
    let server = TestServer::start();
    let files = small_files();
    let m = manifest(V1, &as_refs(&files));

    let begun = server.begin(&m);
    assert_eq!(begun.status, 200, "{}", text(&begun));
    assert_eq!(
        begun.json(),
        json!({"id": "mini", "version": V1, "files": [
            {"name": "basemap.pmtiles", "received": 0},
            {"name": "dem.pmtiles", "received": 0},
        ]})
    );
    for (name, data) in &files {
        let reply = server.put(V1, name, 0, data);
        assert_eq!(reply.status, 200, "{}", text(&reply));
        assert_eq!(reply.json(), json!({"received": data.len()}));
    }
    let committed = server.commit(V1);
    assert_eq!(committed.status, 200, "{}", text(&committed));
    assert_eq!(committed.json(), json!({"published": true}));

    let catalog = server.get("/catalog.json");
    assert_eq!(catalog.status, 200);
    let catalog = catalog.json();
    assert_eq!(catalog["format"], 1);
    assert_eq!(catalog["regions"][0]["id"], "mini");
    assert_eq!(catalog["regions"][0]["path"], format!("packages/mini/{V1}"));
    let served = server.get(&format!("/packages/mini/{V1}/basemap.pmtiles"));
    assert_eq!(served.body, files[0].1);
    assert_eq!(
        server
            .get(&format!("/packages/mini/{V1}/manifest.json"))
            .body,
        m
    );

    let again = server.begin(&m);
    assert_eq!(again.status, 409);
    assert_eq!(
        again.json(),
        json!({"error": "already_published", "same_manifest": true})
    );
    let mut other = small_files();
    other[1].1 = b"other elevation".to_vec();
    let changed = server.begin(&manifest(V1, &as_refs(&other)));
    assert_eq!(changed.status, 409);
    assert_eq!(changed.json()["same_manifest"], false);

    let invalid = server.begin(b"{\"format\": 1}");
    assert_eq!(invalid.status, 400);
    assert_eq!(invalid.json()["error"], "invalid_manifest");

    // An empty file would never be sent: the upload could not end.
    let empty = server.begin(&manifest(
        V1,
        &[("basemap.pmtiles", b"x"), ("dem.pmtiles", b"")],
    ));
    assert_eq!(empty.status, 400);
    assert_eq!(empty.json()["error"], "invalid_manifest");
    assert!(invalid.json()["reason"].is_string());

    let status = server.get("/api/v1/status");
    assert_eq!(status.status, 200);
    let status = status.json();
    assert_eq!(status["api"], 1);
    assert_eq!(status["server"], env!("CARGO_PKG_VERSION"));
    assert!(status["free_bytes"].as_u64().unwrap() > 0);
}

#[test]
fn upload_resumes_after_dropped_connection() {
    let server = TestServer::start();
    let files = small_files();
    let m = manifest(V1, &as_refs(&files));
    server.begin(&m);
    let data = &files[0].1;
    let half = data.len() / 2;

    let mut stream = TcpStream::connect(server.addr()).unwrap();
    let head = format!(
        "PUT {} HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {}\r\nContent-Length: {}\r\n\r\n",
        put_path(V1, "basemap.pmtiles", 0),
        server.key,
        data.len()
    );
    stream.write_all(head.as_bytes()).unwrap();
    stream.write_all(&data[..half]).unwrap();
    stream.flush().unwrap();
    drop(stream);

    eventually("the sent half is stored", || {
        server.received(&m)[0] == ("basemap.pmtiles".to_string(), half as u64)
    });
    let rest = server.put(V1, "basemap.pmtiles", half as u64, &data[half..]);
    assert_eq!(rest.status, 200, "{}", text(&rest));
    assert_eq!(rest.json(), json!({"received": data.len()}));
    assert_eq!(server.put(V1, "dem.pmtiles", 0, &files[1].1).status, 200);
    assert_eq!(server.commit(V1).status, 200);
    let served = server.get(&format!("/packages/mini/{V1}/basemap.pmtiles"));
    assert_eq!(served.body, *data);
}

#[test]
fn upload_resumes_after_server_restart() {
    let mut server = TestServer::start();
    let files = small_files();
    let m = manifest(V1, &as_refs(&files));
    server.begin(&m);
    let data = &files[0].1;
    assert_eq!(
        server.put(V1, "basemap.pmtiles", 0, &data[..1000]).status,
        200
    );

    server.restart();
    assert_eq!(
        server.received(&m),
        vec![
            ("basemap.pmtiles".to_string(), 1000),
            ("dem.pmtiles".to_string(), 0)
        ]
    );
    assert_eq!(
        server
            .put(V1, "basemap.pmtiles", 1000, &data[1000..])
            .status,
        200
    );
    assert_eq!(server.put(V1, "dem.pmtiles", 0, &files[1].1).status, 200);
    assert_eq!(server.commit(V1).status, 200);

    server.restart();
    let catalog = server.get("/catalog.json").json();
    assert_eq!(catalog["regions"][0]["version"], V1);
    assert_eq!(
        server
            .get(&format!("/packages/mini/{V1}/basemap.pmtiles"))
            .body,
        *data
    );
}

#[test]
fn wrong_offset_is_409_with_received() {
    let server = TestServer::start();
    let files = small_files();
    server.begin(&manifest(V1, &as_refs(&files)));
    let data = &files[0].1;

    let ahead = server.put(V1, "basemap.pmtiles", 5, &data[5..]);
    assert_eq!(ahead.status, 409);
    assert_eq!(
        ahead.json(),
        json!({"error": "wrong_offset", "received": 0})
    );
    assert_eq!(
        server.put(V1, "basemap.pmtiles", 0, &data[..10]).status,
        200
    );
    let behind = server.put(V1, "basemap.pmtiles", 0, data);
    assert_eq!(behind.status, 409);
    assert_eq!(
        behind.json(),
        json!({"error": "wrong_offset", "received": 10})
    );

    let unknown_file = server.put(V1, "nope.pmtiles", 0, b"x");
    assert_eq!(unknown_file.status, 404);
    assert_eq!(unknown_file.json()["error"], "unknown_file");
    let unknown_upload = server.put(V2, "basemap.pmtiles", 0, b"x");
    assert_eq!(unknown_upload.status, 404);
    assert_eq!(unknown_upload.json()["error"], "unknown_upload");
    let no_offset = server.api(
        "PUT",
        &format!("/api/v1/uploads/mini/{V1}/basemap.pmtiles"),
        b"x",
    );
    assert_eq!(no_offset.status, 400);
}

#[test]
fn too_many_bytes_is_413_and_nothing_extra_is_kept() {
    let server = TestServer::start();
    let files = small_files();
    let m = manifest(V1, &as_refs(&files));
    server.begin(&m);
    let data = &files[0].1;
    let auth = format!("Authorization: Bearer {}", server.key);

    // Announced too long: refused before anything is written.
    let announced = server.raw(
        format!(
            "PUT {} HTTP/1.1\r\nHost: x\r\n{auth}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            put_path(V1, "basemap.pmtiles", 0),
            data.len() + 1
        )
        .as_bytes(),
    );
    assert_eq!(announced.status, 413);
    assert_eq!(announced.json()["error"], "too_large");
    assert_eq!(server.received(&m)[0].1, 0);

    // Not announced (chunked): the chunk that overflows is not written.
    let mut request = format!(
        "PUT {} HTTP/1.1\r\nHost: x\r\n{auth}\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n",
        put_path(V1, "basemap.pmtiles", 0)
    )
    .into_bytes();
    for chunk in [&data[..], b"extra"] {
        request.extend_from_slice(format!("{:x}\r\n", chunk.len()).as_bytes());
        request.extend_from_slice(chunk);
        request.extend_from_slice(b"\r\n");
    }
    request.extend_from_slice(b"0\r\n\r\n");
    let chunked = server.raw(&request);
    assert_eq!(chunked.status, 413);
    assert_eq!(chunked.json()["error"], "too_large");
    assert_eq!(server.received(&m)[0].1, data.len() as u64);

    // A full file takes no more bytes.
    let more = server.put(V1, "basemap.pmtiles", data.len() as u64, b"x");
    assert_eq!(more.status, 413);
    assert_eq!(server.put(V1, "dem.pmtiles", 0, &files[1].1).status, 200);
    assert_eq!(server.commit(V1).status, 200);
    assert_eq!(
        server
            .get(&format!("/packages/mini/{V1}/basemap.pmtiles"))
            .body,
        *data
    );
}

#[test]
fn corrupted_file_is_422_then_reupload_works() {
    let server = TestServer::start();
    let files = small_files();
    let m = manifest(V1, &as_refs(&files));
    server.begin(&m);
    let mut broken = files[0].1.clone();
    broken[17] ^= 0xff;
    assert_eq!(server.put(V1, "basemap.pmtiles", 0, &broken).status, 200);
    assert_eq!(server.put(V1, "dem.pmtiles", 0, &files[1].1).status, 200);

    let rejected = server.commit(V1);
    assert_eq!(rejected.status, 422);
    assert_eq!(
        rejected.json(),
        json!({"error": "files_rejected", "files": ["basemap.pmtiles"]})
    );
    assert_eq!(server.get("/catalog.json").json()["regions"], json!([]));
    assert_eq!(
        server.received(&m),
        vec![
            ("basemap.pmtiles".to_string(), 0),
            ("dem.pmtiles".to_string(), files[1].1.len() as u64)
        ]
    );
    assert_eq!(
        server.put(V1, "basemap.pmtiles", 0, &files[0].1).status,
        200
    );
    assert_eq!(server.commit(V1).status, 200);
    assert_eq!(
        server.get("/catalog.json").json()["regions"][0]["version"],
        V1
    );

    let gone = server.commit(V1);
    assert_eq!(gone.status, 404);
    assert_eq!(gone.json()["error"], "unknown_upload");
}

#[test]
fn missing_or_wrong_key_is_401() {
    let server = TestServer::start();
    let files = small_files();
    let m = manifest(V1, &as_refs(&files));
    let wrong = format!("{}0", server.key);
    let requests: [(&str, String, &[u8]); 6] = [
        ("POST", "/api/v1/uploads".into(), &m),
        ("PUT", put_path(V1, "dem.pmtiles", 0), b"elevation"),
        ("POST", format!("/api/v1/uploads/mini/{V1}/commit"), b""),
        ("DELETE", format!("/api/v1/uploads/mini/{V1}"), b""),
        ("DELETE", "/api/v1/packages/mini".into(), b""),
        ("GET", "/api/v1/anything".into(), b""),
    ];
    for (method, path, body) in &requests {
        for key in [None, Some(wrong.as_str()), Some("")] {
            let reply = server.request(method, path, key, body);
            assert_eq!(reply.status, 401, "{method} {path} {key:?}");
            assert_eq!(reply.json(), json!({"error": "unauthorized"}));
        }
        // Another scheme with the right key is no bearer token.
        let basic = server.raw(
            format!(
                "{method} {path} HTTP/1.1\r\nHost: x\r\nAuthorization: Basic {}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                server.key
            )
            .as_bytes(),
        );
        assert_eq!(basic.status, 401, "{method} {path} basic");
    }
    // Nothing happened.
    assert!(!server.dir.path().join("library/uploads/mini").exists());
    assert_eq!(server.get("/api/v1/status").status, 200);

    // With the key every request gets past the check.
    assert_eq!(server.begin(&m).status, 200);
    let aborted = server.api("DELETE", &format!("/api/v1/uploads/mini/{V1}"), b"");
    assert_eq!(aborted.status, 204);
    let again = server.api("DELETE", &format!("/api/v1/uploads/mini/{V1}"), b"");
    assert_eq!(again.status, 404);
    assert_eq!(again.json()["error"], "unknown_upload");
}

#[test]
fn key_never_appears_in_any_response_or_log() {
    let server = TestServer::start();
    let files = small_files();
    let m = manifest(V1, &as_refs(&files));
    let key = server.key.clone();
    let mut replies = vec![
        server.request("POST", "/api/v1/uploads", Some(&format!("{key}x")), &m),
        server.request("POST", "/api/v1/uploads", Some(&key[..40]), &m),
        server.begin(&m),
        server.begin(b"not json"),
        server.put(V1, "basemap.pmtiles", 3, b"x"),
        server.put(V1, "unknown", 0, b"x"),
        server.commit(V1),
        server.get("/api/v1/status"),
        server.get("/catalog.json"),
        server.get("/nothing"),
    ];
    replies.push(server.raw(
        format!(
            "POST /api/v1/uploads HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {key}\r\nContent-Length: 2000000\r\nConnection: close\r\n\r\n"
        )
        .as_bytes(),
    ));
    for reply in &replies {
        assert!(!String::from_utf8_lossy(&reply.body).contains(&key));
        for (name, value) in &reply.headers {
            assert!(!value.contains(&key), "header {name}");
        }
    }
    let log = server.log();
    assert!(log.len() >= replies.len(), "{log:#?}");
    for line in &log {
        assert!(!line.contains(&key[..16]), "{line}");
    }
}

#[test]
fn manifest_larger_than_1_mib_is_refused() {
    let server = TestServer::start();
    let files = small_files();
    let mut m = manifest(V1, &as_refs(&files));
    // Whitespace after the JSON keeps the manifest valid.
    m.resize(1 << 20, b' ');
    assert_eq!(server.begin(&m).status, 200);

    let mut too_big = manifest(V2, &as_refs(&files));
    too_big.resize((1 << 20) + 1, b' ');
    let head = format!(
        "POST /api/v1/uploads HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        server.key,
        too_big.len()
    );
    let refused = server.raw(head.as_bytes());
    assert_eq!(refused.status, 413);
    assert_eq!(refused.json(), json!({"error": "too_large"}));

    // Without an announced length the limit holds as well.
    let mut request = format!(
        "POST /api/v1/uploads HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {}\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n{:x}\r\n",
        server.key,
        too_big.len()
    )
    .into_bytes();
    request.extend_from_slice(&too_big);
    request.extend_from_slice(b"\r\n0\r\n\r\n");
    let chunked = server.raw(&request);
    assert_eq!(chunked.status, 413);
    // The upload of V1 is the only one.
    assert!(
        !server
            .dir
            .path()
            .join(format!("library/uploads/mini/{V2}"))
            .exists()
    );
}

#[test]
fn disk_full_during_put_is_507_and_server_keeps_running() {
    let server = TestServer::start();
    let files = small_files();
    let m = manifest(V1, &as_refs(&files));
    server.begin(&m);
    let data = &files[0].1;

    server.library().fail_writes_after(Some(1000));
    let full = server.put(V1, "basemap.pmtiles", 0, data);
    assert_eq!(full.status, 507, "{}", text(&full));
    assert_eq!(full.json()["error"], "no_space");
    assert_eq!(server.get("/api/v1/status").status, 200);
    assert_eq!(server.received(&m)[0].1, 1000);

    server.library().fail_writes_after(None);
    let rest = server.put(V1, "basemap.pmtiles", 1000, &data[1000..]);
    assert_eq!(rest.status, 200, "{}", text(&rest));
    assert_eq!(server.put(V1, "dem.pmtiles", 0, &files[1].1).status, 200);
    assert_eq!(server.commit(V1).status, 200);
    assert_eq!(
        server
            .get(&format!("/packages/mini/{V1}/basemap.pmtiles"))
            .body,
        *data
    );
}

#[test]
fn removed_package_leaves_catalog_and_is_404_for_unknown_id() {
    let server = TestServer::start();
    let files = small_files();
    server.publish(&manifest(V1, &as_refs(&files)), &as_refs(&files));
    assert_eq!(
        server.get("/catalog.json").json()["regions"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    let removed = server.api("DELETE", "/api/v1/packages/mini", b"");
    assert_eq!(removed.status, 204);
    assert!(removed.body.is_empty());
    assert_eq!(server.get("/catalog.json").json()["regions"], json!([]));
    // Phones still downloading the removed version can finish.
    assert_eq!(
        server.get(&format!("/packages/mini/{V1}/dem.pmtiles")).body,
        files[1].1
    );

    for id in ["mini", "nope"] {
        let reply = server.api("DELETE", &format!("/api/v1/packages/{id}"), b"");
        assert_eq!(reply.status, 404, "{id}");
        assert_eq!(reply.json(), json!({"error": "unknown_package"}));
    }
}

/// Opens a `PUT` of the whole of `data` to `name` and sends only `sent` of it.
fn start_put(server: &TestServer, name: &str, data: &[u8], sent: usize) -> TcpStream {
    let mut stream = TcpStream::connect(server.addr()).unwrap();
    let head = format!(
        "PUT {} HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        put_path(V1, name, 0),
        server.key,
        data.len()
    );
    stream.write_all(head.as_bytes()).unwrap();
    stream.write_all(&data[..sent]).unwrap();
    stream.flush().unwrap();
    stream
}

#[test]
fn second_put_to_a_file_being_written_is_409_upload_busy() {
    let server = TestServer::start();
    let files = small_files();
    let m = manifest(V1, &as_refs(&files));
    server.begin(&m);
    let data = &files[0].1;
    let half = data.len() / 2;

    let mut first = start_put(&server, "basemap.pmtiles", data, half);
    eventually("the first half is stored", || {
        server.received(&m)[0].1 == half as u64
    });
    for offset in [0, half as u64] {
        let second = server.put(V1, "basemap.pmtiles", offset, &data[half..]);
        assert_eq!(second.status, 409, "{}", text(&second));
        assert_eq!(second.json(), json!({"error": "upload_busy"}));
    }
    // Other files of the upload are not blocked.
    assert_eq!(server.put(V1, "dem.pmtiles", 0, &files[1].1).status, 200);

    first.write_all(&data[half..]).unwrap();
    let mut reply = Vec::new();
    std::io::Read::read_to_end(&mut first, &mut reply).unwrap();
    let reply = common::parse_reply(&reply);
    assert_eq!(reply.status, 200, "{}", text(&reply));
    assert_eq!(reply.json(), json!({"received": data.len()}));
    assert_eq!(server.commit(V1).status, 200);
    assert_eq!(
        server
            .get(&format!("/packages/mini/{V1}/basemap.pmtiles"))
            .body,
        *data
    );
}

#[test]
fn dropped_put_releases_the_file() {
    let server = TestServer::start();
    let files = small_files();
    let m = manifest(V1, &as_refs(&files));
    server.begin(&m);
    let data = &files[0].1;

    drop(start_put(&server, "basemap.pmtiles", data, 1000));
    let mut rest = None;
    eventually("a new PUT is accepted", || {
        let received = server.received(&m)[0].1;
        let reply = server.put(V1, "basemap.pmtiles", received, &data[received as usize..]);
        let accepted = reply.status == 200;
        if !accepted {
            // Bytes of the dropped PUT may still arrive between asking and sending.
            let error = reply.json()["error"].clone();
            assert!(
                error == "upload_busy" || error == "wrong_offset",
                "{}",
                text(&reply)
            );
        }
        rest = Some(reply);
        accepted
    });
    assert_eq!(rest.unwrap().json(), json!({"received": data.len()}));
    assert_eq!(server.put(V1, "dem.pmtiles", 0, &files[1].1).status, 200);
    assert_eq!(server.commit(V1).status, 200);
}

#[test]
fn overlong_file_never_blocks_an_upload() {
    let server = TestServer::start();
    let files = small_files();
    let m = manifest(V1, &as_refs(&files));
    server.begin(&m);
    let data = &files[0].1;
    let part = server
        .dir
        .path()
        .join(format!("library/uploads/mini/{V1}/basemap.pmtiles.part"));
    let overlong = [data.as_slice(), b"spare"].concat();

    // Found when resuming: deleted and reported as nothing received.
    std::fs::write(&part, &overlong).unwrap();
    assert_eq!(server.received(&m)[0].1, 0);
    assert!(!part.exists());

    // Found by commit: rejected and deleted.
    assert_eq!(server.put(V1, "dem.pmtiles", 0, &files[1].1).status, 200);
    std::fs::write(&part, &overlong).unwrap();
    let rejected = server.commit(V1);
    assert_eq!(rejected.status, 422);
    assert_eq!(
        rejected.json(),
        json!({"error": "files_rejected", "files": ["basemap.pmtiles"]})
    );
    assert_eq!(server.received(&m)[0].1, 0);
    assert_eq!(server.put(V1, "basemap.pmtiles", 0, data).status, 200);
    assert_eq!(server.commit(V1).status, 200);
}

#[test]
fn malformed_path_is_a_json_404() {
    let server = TestServer::start();
    let requests = [
        ("POST", "/api/v1/uploads/mini/%ff/commit", "unknown_upload"),
        ("DELETE", "/api/v1/uploads/mini/%ff", "unknown_upload"),
        ("DELETE", "/api/v1/packages/%ff", "unknown_package"),
        (
            "PUT",
            "/api/v1/uploads/mini/%ff/dem.pmtiles?offset=0",
            "unknown_upload",
        ),
    ];
    for (method, path, code) in requests {
        let reply = server.raw(
            format!(
                "{method} {path} HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                server.key
            )
            .as_bytes(),
        );
        assert_eq!(reply.status, 404, "{method} {path}");
        assert_eq!(reply.json(), json!({"error": code}), "{method} {path}");
    }
}

#[test]
fn file_larger_than_2_mib_uploads_in_one_put() {
    let server = TestServer::start();
    let big: Vec<u8> = (0..3u32 << 20).map(|i| (i % 253) as u8).collect();
    let files = [("basemap.pmtiles", big.as_slice())];
    server.publish(&manifest(V1, &files), &files);
    let served = server.get(&format!("/packages/mini/{V1}/basemap.pmtiles"));
    assert_eq!(served.status, 200);
    assert!(served.body == big, "served file differs");
}
