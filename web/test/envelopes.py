"""Produce local synthetic test files. The ephemeral signing key never leaves memory."""
import base64
from datetime import datetime, timedelta, timezone
import hashlib
from pathlib import Path
import sys

import pymupdf
from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import padding, rsa
from cryptography.hazmat.primitives.serialization import pkcs7
from cryptography.x509.oid import NameOID
from lxml import etree as xml

out = Path(__file__).resolve().parents[2] / 'target'
out.mkdir(exist_ok=True)
data = (Path(sys.argv[1]) / 'samples/en16931-cii-sample.xml').read_bytes()
doc = pymupdf.open()
doc.new_page().insert_text((72, 72), 'X-Ray sample / EUR 595.00')
doc.embfile_add('factur-x.xml', data)
doc.set_xml_metadata("""<x:xmpmeta xmlns:x="adobe:ns:meta/">
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:Description rdf:about="" xmlns:fx="urn:factur-x:pdfa:CrossIndustryDocument:invoice:1p0#"
 xmlns:pdfaid="http://www.aiim.org/pdfa/ns/id/">
<fx:ConformanceLevel>EN16931</fx:ConformanceLevel><pdfaid:part>3</pdfaid:part>
<pdfaid:conformance>B</pdfaid:conformance></rdf:Description></rdf:RDF></x:xmpmeta>""")
doc.save(out / 'hybrid.pdf', pretty=True)

key = rsa.generate_private_key(public_exponent=65537, key_size=2048)
name = x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, 'X-Ray synthetic')])
now = datetime.now(timezone.utc)
cert = (x509.CertificateBuilder().subject_name(name).issuer_name(name)
        .public_key(key.public_key()).serial_number(123).not_valid_before(now)
        .not_valid_after(now + timedelta(days=1)).sign(key, hashes.SHA256()))
signed = (pkcs7.PKCS7SignatureBuilder().set_data(data)
          .add_signer(cert, key, hashes.SHA256())
          .sign(serialization.Encoding.DER, [pkcs7.PKCS7Options.Binary]))
(out / 'signed.p7m').write_bytes(signed)

def b64(value):
    return base64.b64encode(value).decode('ascii')

def canonical(node):
    return xml.tostring(node, method='c14n', exclusive=True)

ds = 'http://www.w3.org/2000/09/xmldsig#'
exc = 'http://www.w3.org/2001/10/xml-exc-c14n#'
invoice = xml.fromstring(b'<Invoice><ID>INV-TEST</ID><PayableAmount>100.00</PayableAmount></Invoice>')
digest = b64(hashlib.sha256(canonical(invoice)).digest())
signature = xml.SubElement(invoice, '{%s}Signature' % ds, nsmap={'ds':ds})

def sub(node, tag, **attrs):
    return xml.SubElement(node, '{%s}%s' % (ds, tag), **attrs)

info = sub(signature, 'SignedInfo')
sub(info, 'CanonicalizationMethod', Algorithm=exc)
sub(info, 'SignatureMethod', Algorithm='http://www.w3.org/2001/04/xmldsig-more#rsa-sha256')
ref = sub(info, 'Reference', URI='')
transforms = sub(ref, 'Transforms')
sub(transforms, 'Transform', Algorithm=ds+'enveloped-signature')
sub(transforms, 'Transform', Algorithm=exc)
sub(ref, 'DigestMethod', Algorithm='http://www.w3.org/2001/04/xmlenc#sha256')
sub(ref, 'DigestValue').text = digest
sub(signature, 'SignatureValue').text = b64(key.sign(canonical(info), padding.PKCS1v15(), hashes.SHA256()))
xdata = sub(sub(signature, 'KeyInfo'), 'X509Data')
sub(xdata, 'X509Certificate').text = b64(cert.public_bytes(serialization.Encoding.DER))
(out / 'signed.xml').write_bytes(xml.tostring(invoice))
