# Eternal file formats

Owner-approved extensions: .elvl (level), .etz (tileset), .epf (prefab), .eob (object), .egm (game mode), .ear (arena), .ezn (zone), .ebt (bot). Only ELV has an initial codec; other formats are reserved names, not implemented formats. Do not migrate existing configurations without compatibility review. Icons and OS associations are deferred.

## ELV v1 prototype

All integers little endian. Header: four bytes ELV followed by NUL; u16 version (1); u16 square edge (512 or 1024); u64 payload length; u32 CRC-32/ISO-HDLC of payload. Remaining bytes are legacy LVL payload in local coordinates. Header is 20 bytes. Reject unsupported versions, invalid edges, length mismatches, CRC mismatches and invalid legacy records. Small maps cannot carry an embedded BMP and must have in-bounds records. 1024 maps preserve opaque legacy data as the legacy editor does. CRC covers payload only, not header; not a security/authentication mechanism.

Native 512 coordinates remain local. Legacy export centers them by adding 256 to x and y. Native export never overwrites an existing file. Input path is first CLI argument, output stem second; Ctrl+S writes ELV and Ctrl+Shift+S writes LVL. No file dialog yet. No independent layers, extended IDs, sectors, entities or runtime loader yet. Future versions should define explicit chunks and migration; v1 is a provisional review format, not a frozen public specification.

## Remaining work

Native layer model, wider tile identifiers and safe compatibility reports; ETZ graphics rows preserving original 19x10 positions; EPF selection/transform/prefab tools; configurable generator, image import, clearance validation, integrated Hangar editor, visual polish. Preserve gameplay rules as separate work.


Native level files now use `.elvl`. Earlier prototype `.elv` files remain readable; the internal binary magic stays unchanged for compatibility.
