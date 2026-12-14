<?xml version="1.0" encoding="UTF-8"?>
<!-- Copyright (c) 2025-2026 Can Matik. SPDX-License-Identifier: Apache-2.0 OR MIT -->
<schema xmlns="http://purl.oclc.org/dsdl/schematron" queryBinding="xslt2">
 <title>Invoice net reconciliation</title>
 <ns prefix="cbc" uri="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2"/>
 <ns prefix="cac" uri="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2"/>
 <ns prefix="xs" uri="http://www.w3.org/2001/XMLSchema"/>
 <pattern id="Totals"><rule context="cac:LegalMonetaryTotal">
 <assert id="BR-CO-10" flag="fatal" test="xs:decimal(cbc:LineExtensionAmount) = sum(//cac:InvoiceLine/cbc:LineExtensionAmount)">Net total must equal the sum of the invoice lines.</assert>
 </rule></pattern>
</schema>
