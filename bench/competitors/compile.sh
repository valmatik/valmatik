# Copyright (c) 2025-2026 Can Matik
# SPDX-License-Identifier: Apache-2.0 OR MIT
set -e
for f in CEN PEPPOL;do
 java -cp '../saxon/*' net.sf.saxon.Transform -xsl:sx/xslt/2.0/compile-for-svrl.xsl -s:../valmatik-v4.1.0/rules/$f-EN16931-UBL.sch -o:$f.xsl
 node node_modules/xslt3/xslt3.js -xsl:$f.xsl -export:$f.sef.json -nogo
 echo $f-ok
done
