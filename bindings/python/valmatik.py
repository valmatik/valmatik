# ============================================================================
# ValMatik v1.0.0 Community Edition - Created & Architected by Can Matik (2025-2026)
# Zero-Copy Python ctypes C-ABI Bridge for `libvalmatik` v1.0.0
# ============================================================================
import ctypes
import json


class ValMatik:
    def __init__(self, lib_path: str, label: str = "ValMatik v1.0.0 (by Can Matik)"):
        self._lib = ctypes.CDLL(lib_path)
        self._lib.valmatik_v4_author.argtypes = []
        self._lib.valmatik_v4_author.restype = ctypes.c_char_p

        self._lib.valmatik_v4_pipeline_new.argtypes = [ctypes.c_char_p]
        self._lib.valmatik_v4_pipeline_new.restype = ctypes.c_void_p

        self._lib.valmatik_v4_pipeline_add_sch.argtypes = [
            ctypes.c_void_p, ctypes.c_char_p, ctypes.c_char_p, ctypes.c_char_p
        ]
        self._lib.valmatik_v4_pipeline_add_sch.restype = ctypes.c_int32

        self._lib.valmatik_v4_pipeline_add_xsd.argtypes = [
            ctypes.c_void_p, ctypes.c_char_p, ctypes.c_char_p
        ]
        self._lib.valmatik_v4_pipeline_add_xsd.restype = ctypes.c_int32

        self._lib.valmatik_v4_validate_json.argtypes = [
            ctypes.c_void_p, ctypes.c_char_p, ctypes.c_size_t
        ]
        self._lib.valmatik_v4_validate_json.restype = ctypes.c_void_p

        self._lib.valmatik_v4_string_free.argtypes = [ctypes.c_void_p]
        self._lib.valmatik_v4_pipeline_free.argtypes = [ctypes.c_void_p]

        self.author = self._lib.valmatik_v4_author().decode("utf-8")
        self._pipe = self._lib.valmatik_v4_pipeline_new(label.encode("utf-8"))

    def add_sch(self, path: str, source_label: str = "Schematron", key: str = "rules") -> None:
        rc = self._lib.valmatik_v4_pipeline_add_sch(
            self._pipe, path.encode("utf-8"), source_label.encode("utf-8"), key.encode("utf-8")
        )
        if rc != 0:
            raise RuntimeError(f"Failed compiling Schematron '{path}' (rc={rc})")

    def add_xsd(self, path: str, source_label: str = "W3C XSD 1.0") -> None:
        rc = self._lib.valmatik_v4_pipeline_add_xsd(
            self._pipe, path.encode("utf-8"), source_label.encode("utf-8")
        )
        if rc != 0:
            raise RuntimeError(f"Failed compiling XSD '{path}' (rc={rc})")

    def validate(self, doc_bytes: bytes) -> dict:
        ptr = self._lib.valmatik_v4_validate_json(self._pipe, doc_bytes, len(doc_bytes))
        if not ptr:
            raise RuntimeError("valmatik_v4_validate_json returned null")
        try:
            raw_json = ctypes.cast(ptr, ctypes.c_char_p).value.decode("utf-8")
            return json.loads(raw_json)
        finally:
            self._lib.valmatik_v4_string_free(ptr)

    def __del__(self):
        if getattr(self, "_pipe", None):
            self._lib.valmatik_v4_pipeline_free(self._pipe)
            self._pipe = None
