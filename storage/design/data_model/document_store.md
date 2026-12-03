# Document Store

## Purpose

`DocumentStore<A, D>` holds a `FilesystemRepository<A, D>` or a `GcsDocumentRepository<A, D>`
behind one type. Code that reads or writes documents names this type, and the code that builds the
store picks the backend. [ADR 0098](../../../docs/adr/0098-document-store-enum-for-the-raw-store.md)
records why the store is an enum.

The module lives in `storage/src/implementations/repository/document_store/`. Only the feature
`gcs` compiles it.

## Variants

| Variant | Holds | Location |
| ------- | ----- | -------- |
| `Filesystem` | `FilesystemRepository<A, D>` | A root directory |
| `Gcs` | `GcsDocumentRepository<A, D>` | A bucket and a prefix |

Both backends use the same layout ([`gcs_document_store.md`](gcs_document_store.md), "Object
Layout"). Both map a key to the same relative path. So a filesystem store whose root holds a
copy of the objects under a GCS prefix reads them, and the reverse.

`From` turns a repository of either backend into the store.

## Traits

The store implements `WriteRepository` for a writing access, and `ReadRepository` and
`ListRepository` for a reading access. Each method calls the method of the repository in the
variant, so errors and order are those of the backend.

The store implements `Debug`, `Display`, `Clone`, `PartialEq`, `Eq`, `PartialOrd`, `Ord`, `Hash`,
and `Serialize` for every document type. `Display` and `Serialize` are those of the repository in
the variant. A filesystem store sorts before a GCS store.

## Reader

`reader` returns a `DocumentStore<Read, D>` on the same backend and at the same location. A
filesystem reader has the root of the store. A GCS reader shares the client of the store.

## See Also

- [`gcs_document_store.md`](gcs_document_store.md): the GCS backend.
- [`repository_listing.md`](repository_listing.md): the listing trait.
