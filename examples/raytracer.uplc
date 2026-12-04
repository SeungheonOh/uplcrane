(program 1.0.0
  [(lam z
    [(lam isqrt
      [(lam sky
        [(lam inShadow
          [(lam shadeHit
            [(lam trace
              [(lam renderSpan
                [(lam renderRows
                  [[(builtin appendByteString)
                    [[(builtin appendByteString) (con bytestring #50360a323430203138300a3235350a)] [[renderRows (con integer 0)] (con integer 90)]]] [[renderRows (con integer 90)] (con integer 180)]])
                [z
                  (lam rowsSelf
                    (lam y0
                      (lam y1
                        (force [[[(force (builtin ifThenElse))
                            [[(builtin lessThanEqualsInteger) [[(builtin subtractInteger) y1] y0]] (con integer 1)]]
                            (delay [[[renderSpan y0] (con integer 0)] (con integer 240)])]
                            (delay
                              [(lam ymid
                                [[(builtin appendByteString) [[rowsSelf y0] ymid]] [[rowsSelf ymid] y1]])
                              [[(builtin quotientInteger) [[(builtin addInteger) y0] y1]] (con integer 2)]])]))))]])
              [z
                (lam spanSelf
                  (lam py
                    (lam x0
                      (lam x1
                        (force [[[(force (builtin ifThenElse))
                            [[(builtin lessThanEqualsInteger) [[(builtin subtractInteger) x1] x0]] (con integer 1)]]
                            (delay
                              [(lam px
                                [(lam vx
                                  [(lam vy
                                    [(lam rx
                                      [(lam ry
                                        [(lam rz
                                          [(lam dLen
                                            [(lam dx
                                              [(lam dy
                                                [(lam dz
                                                  [(lam col
                                                    [(lam gr
                                                      [(lam gg
                                                        [(lam gb
                                                          [[(builtin consByteString) gr]
                                                            [[(builtin consByteString) gg] [[(builtin consByteString) gb] (con bytestring #)]]])
                                                        [(lam gc
                                                          (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) gc] (con integer 0)]] (delay (con integer 0))]
                                                              (delay
                                                                (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 255)] gc]] (delay (con integer 255))] (delay gc)]))]))
                                                        [isqrt
                                                          [[(builtin multiplyInteger)
                                                            [[(builtin subtractInteger) col]
                                                              [[(builtin multiplyInteger) [[(builtin quotientInteger) col] (con integer 256)]] (con integer 256)]]] (con integer 255)]]]])
                                                      [(lam gc
                                                        (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) gc] (con integer 0)]] (delay (con integer 0))]
                                                            (delay
                                                              (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 255)] gc]] (delay (con integer 255))] (delay gc)]))]))
                                                      [isqrt
                                                        [[(builtin multiplyInteger)
                                                          [[(builtin subtractInteger) [[(builtin quotientInteger) col] (con integer 256)]]
                                                            [[(builtin multiplyInteger) [[(builtin quotientInteger) col] (con integer 65536)]] (con integer 256)]]] (con integer 255)]]]])
                                                    [(lam gc
                                                      (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) gc] (con integer 0)]] (delay (con integer 0))]
                                                          (delay
                                                            (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 255)] gc]] (delay (con integer 255))] (delay gc)]))]))
                                                    [isqrt
                                                      [[(builtin multiplyInteger) [[(builtin quotientInteger) col] (con integer 65536)]] (con integer 255)]]]])
                                                  [[[[[[[trace (con integer 0)] (con integer 5530)] (con integer -18842)] dx] dy] dz] (con integer 3)]])
                                                [[(builtin quotientInteger) [[(builtin multiplyInteger) rz] (con integer 4096)]] dLen]])
                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) ry] (con integer 4096)]] dLen]])
                                            [[(builtin quotientInteger) [[(builtin multiplyInteger) rx] (con integer 4096)]] dLen]])
                                          [isqrt
                                            [[(builtin addInteger)
                                              [[(builtin addInteger) [[(builtin multiplyInteger) rx] rx]] [[(builtin multiplyInteger) ry] ry]]] [[(builtin multiplyInteger) rz] rz]]]])
                                        [[(builtin addInteger)
                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) vy] (con integer 556)]] (con integer 4096)]] (con integer 4058)]])
                                      [[(builtin addInteger)
                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) vy] (con integer 4058)]] (con integer 4096)]] (con integer -556)]])
                                    vx])
                                  [[(builtin quotientInteger)
                                    [[(builtin multiplyInteger)
                                      [[(builtin subtractInteger) (con integer 180)]
                                        [[(builtin addInteger) [[(builtin multiplyInteger) py] (con integer 2)]] (con integer 1)]]] (con integer 2300)]] (con integer 180)]])
                                [[(builtin quotientInteger)
                                  [[(builtin multiplyInteger)
                                    [[(builtin subtractInteger)
                                      [[(builtin addInteger) [[(builtin multiplyInteger) px] (con integer 2)]] (con integer 1)]] (con integer 240)]] (con integer 9200)]] (con integer 720)]])
                              x0])]
                            (delay
                              [(lam xmid
                                [[(builtin appendByteString) [[[spanSelf py] x0] xmid]] [[[spanSelf py] xmid] x1]])
                              [[(builtin quotientInteger) [[(builtin addInteger) x0] x1]] (con integer 2)]])])))))]])
            [z
              (lam traceSelf
                (lam ox
                  (lam oy
                    (lam oz
                      (lam dx
                        (lam dy
                          (lam dz
                            (lam depth
                              [(lam t0
                                [(lam t1
                                  [(lam t2
                                    [(lam t3
                                      [(lam t4
                                        [(lam t5
                                          (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) t0] t1]]
                                              (delay
                                                [(lam ta
                                                  [(lam ia
                                                    (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) t2] t3]]
                                                        (delay
                                                          [(lam tb
                                                            [(lam ib
                                                              (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) t4] t5]]
                                                                  (delay
                                                                    [(lam tc
                                                                      [(lam ic
                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) ta] tb]]
                                                                            (delay
                                                                              [(lam tab
                                                                                [(lam iab
                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) tab] tc]]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          iab])
                                                                                        tab])]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          ic])
                                                                                        tc])]))
                                                                                ia])
                                                                              ta])]
                                                                            (delay
                                                                              [(lam tab
                                                                                [(lam iab
                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) tab] tc]]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          iab])
                                                                                        tab])]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          ic])
                                                                                        tc])]))
                                                                                ib])
                                                                              tb])]))
                                                                      (con integer 4)])
                                                                    t4])]
                                                                  (delay
                                                                    [(lam tc
                                                                      [(lam ic
                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) ta] tb]]
                                                                            (delay
                                                                              [(lam tab
                                                                                [(lam iab
                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) tab] tc]]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          iab])
                                                                                        tab])]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          ic])
                                                                                        tc])]))
                                                                                ia])
                                                                              ta])]
                                                                            (delay
                                                                              [(lam tab
                                                                                [(lam iab
                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) tab] tc]]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          iab])
                                                                                        tab])]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          ic])
                                                                                        tc])]))
                                                                                ib])
                                                                              tb])]))
                                                                      (con integer 5)])
                                                                    t5])]))
                                                            (con integer 2)])
                                                          t2])]
                                                        (delay
                                                          [(lam tb
                                                            [(lam ib
                                                              (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) t4] t5]]
                                                                  (delay
                                                                    [(lam tc
                                                                      [(lam ic
                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) ta] tb]]
                                                                            (delay
                                                                              [(lam tab
                                                                                [(lam iab
                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) tab] tc]]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          iab])
                                                                                        tab])]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          ic])
                                                                                        tc])]))
                                                                                ia])
                                                                              ta])]
                                                                            (delay
                                                                              [(lam tab
                                                                                [(lam iab
                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) tab] tc]]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          iab])
                                                                                        tab])]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          ic])
                                                                                        tc])]))
                                                                                ib])
                                                                              tb])]))
                                                                      (con integer 4)])
                                                                    t4])]
                                                                  (delay
                                                                    [(lam tc
                                                                      [(lam ic
                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) ta] tb]]
                                                                            (delay
                                                                              [(lam tab
                                                                                [(lam iab
                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) tab] tc]]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          iab])
                                                                                        tab])]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          ic])
                                                                                        tc])]))
                                                                                ia])
                                                                              ta])]
                                                                            (delay
                                                                              [(lam tab
                                                                                [(lam iab
                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) tab] tc]]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          iab])
                                                                                        tab])]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          ic])
                                                                                        tc])]))
                                                                                ib])
                                                                              tb])]))
                                                                      (con integer 5)])
                                                                    t5])]))
                                                            (con integer 3)])
                                                          t3])]))
                                                  (con integer 0)])
                                                t0])]
                                              (delay
                                                [(lam ta
                                                  [(lam ia
                                                    (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) t2] t3]]
                                                        (delay
                                                          [(lam tb
                                                            [(lam ib
                                                              (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) t4] t5]]
                                                                  (delay
                                                                    [(lam tc
                                                                      [(lam ic
                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) ta] tb]]
                                                                            (delay
                                                                              [(lam tab
                                                                                [(lam iab
                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) tab] tc]]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          iab])
                                                                                        tab])]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          ic])
                                                                                        tc])]))
                                                                                ia])
                                                                              ta])]
                                                                            (delay
                                                                              [(lam tab
                                                                                [(lam iab
                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) tab] tc]]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          iab])
                                                                                        tab])]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          ic])
                                                                                        tc])]))
                                                                                ib])
                                                                              tb])]))
                                                                      (con integer 4)])
                                                                    t4])]
                                                                  (delay
                                                                    [(lam tc
                                                                      [(lam ic
                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) ta] tb]]
                                                                            (delay
                                                                              [(lam tab
                                                                                [(lam iab
                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) tab] tc]]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          iab])
                                                                                        tab])]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          ic])
                                                                                        tc])]))
                                                                                ia])
                                                                              ta])]
                                                                            (delay
                                                                              [(lam tab
                                                                                [(lam iab
                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) tab] tc]]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          iab])
                                                                                        tab])]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          ic])
                                                                                        tc])]))
                                                                                ib])
                                                                              tb])]))
                                                                      (con integer 5)])
                                                                    t5])]))
                                                            (con integer 2)])
                                                          t2])]
                                                        (delay
                                                          [(lam tb
                                                            [(lam ib
                                                              (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) t4] t5]]
                                                                  (delay
                                                                    [(lam tc
                                                                      [(lam ic
                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) ta] tb]]
                                                                            (delay
                                                                              [(lam tab
                                                                                [(lam iab
                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) tab] tc]]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          iab])
                                                                                        tab])]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          ic])
                                                                                        tc])]))
                                                                                ia])
                                                                              ta])]
                                                                            (delay
                                                                              [(lam tab
                                                                                [(lam iab
                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) tab] tc]]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          iab])
                                                                                        tab])]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          ic])
                                                                                        tc])]))
                                                                                ib])
                                                                              tb])]))
                                                                      (con integer 4)])
                                                                    t4])]
                                                                  (delay
                                                                    [(lam tc
                                                                      [(lam ic
                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) ta] tb]]
                                                                            (delay
                                                                              [(lam tab
                                                                                [(lam iab
                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) tab] tc]]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          iab])
                                                                                        tab])]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          ic])
                                                                                        tc])]))
                                                                                ia])
                                                                              ta])]
                                                                            (delay
                                                                              [(lam tab
                                                                                [(lam iab
                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) tab] tc]]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          iab])
                                                                                        tab])]
                                                                                      (delay
                                                                                        [(lam bestT
                                                                                          [(lam bestId
                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                [[(builtin lessThanInteger) bestT] (con integer 99999999)]]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 0)]]
                                                                                                      (delay
                                                                                                        [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 0)]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) ox]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 0)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oy]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 4301)]] (con integer 4096)]] (con integer 4301)]]
                                                                                                          [[(builtin quotientInteger)
                                                                                                            [[(builtin multiplyInteger)
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger) oz]
                                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer 1638)]] (con integer 4096)]] (con integer 4301)]] (con integer 15002870)] (con integer 3360)])]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 1)]]
                                                                                                            (delay
                                                                                                              [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 1)]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) ox]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -7578)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oy]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 3072)]] (con integer 4096)]] (con integer 3072)]]
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                    [[(builtin subtractInteger)
                                                                                                                      [[(builtin addInteger) oz]
                                                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -1434)]] (con integer 4096)]] (con integer 3072)]] (con integer 15410238)] (con integer 1550)])]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 2)]]
                                                                                                                  (delay
                                                                                                                    [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 2)]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) ox]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 7168)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oy]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 2867)]] (con integer 4096)]] (con integer 2867)]]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger)
                                                                                                                          [[(builtin subtractInteger)
                                                                                                                            [[(builtin addInteger) oz]
                                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -819)]] (con integer 4096)]] (con integer 2867)]] (con integer 1877238)] (con integer 1720)])]
                                                                                                                  (delay
                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 3)]]
                                                                                                                        (delay
                                                                                                                          [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 3)]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) ox]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer -2130)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oy]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1720)]] (con integer 4096)]] (con integer 1720)]]
                                                                                                                            [[(builtin quotientInteger)
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin subtractInteger)
                                                                                                                                  [[(builtin addInteger) oz]
                                                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -6758)]] (con integer 4096)]] (con integer 1720)]] (con integer 16300584)] (con integer 2250)])]
                                                                                                                        (delay
                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) bestId] (con integer 4)]]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 4)]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) ox]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dx]] (con integer 4096)]]] (con integer 3482)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oy]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dy]] (con integer 4096)]]] (con integer 1475)]] (con integer 4096)]] (con integer 1475)]]
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin subtractInteger)
                                                                                                                                        [[(builtin addInteger) oz]
                                                                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) bestT] dz]] (con integer 4096)]]] (con integer -7168)]] (con integer 4096)]] (con integer 1475)]] (con integer 11159800)] (con integer 1850)])]
                                                                                                                              (delay
                                                                                                                                [[[[[[[[[[[[[[[shadeHit traceSelf] ox] oy] oz] dx] dy] dz] depth] bestT] (con integer 5)] (con integer 0)] (con integer 4096)] (con integer 0)] (con integer 0)] (con integer 1150)])]))]))]))]))]))] (delay [[[sky dx] dy] dz])]))
                                                                                          ic])
                                                                                        tc])]))
                                                                                ib])
                                                                              tb])]))
                                                                      (con integer 5)])
                                                                    t5])]))
                                                            (con integer 3)])
                                                          t3])]))
                                                  (con integer 1)])
                                                t1])]))
                                        (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) dy] (con integer -16)]]
                                            (delay
                                              [(lam tf
                                                (force [[[(force (builtin ifThenElse))
                                                    (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 48)] tf]]
                                                        (delay [[(builtin lessThanInteger) tf] (con integer 245760)])] (delay (con bool False))])] (delay tf)] (delay (con integer 100000000))]))
                                              [[(builtin quotientInteger)
                                                [[(builtin multiplyInteger) [[(builtin subtractInteger) (con integer 0)] oy]] (con integer 4096)]] dy]])] (delay (con integer 100000000))])])
                                      [(lam ocxs4
                                        [(lam ocys4
                                          [(lam oczs4
                                            [(lam bs4
                                              (force [[[(force (builtin ifThenElse))
                                                  [[(builtin lessThanEqualsInteger) (con integer 0)] bs4]] (delay (con integer 100000000))]
                                                  (delay
                                                    [(lam discs4
                                                      (force [[[(force (builtin ifThenElse))
                                                          [[(builtin lessThanEqualsInteger) discs4] (con integer 0)]] (delay (con integer 100000000))]
                                                          (delay
                                                            [(lam hts4
                                                              (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 48)] hts4]] (delay hts4)] (delay (con integer 100000000))]))
                                                            [[(builtin subtractInteger) [[(builtin subtractInteger) (con integer 0)] bs4]] [isqrt discs4]]])]))
                                                    [[(builtin subtractInteger) [[(builtin multiplyInteger) bs4] bs4]]
                                                      [[(builtin subtractInteger)
                                                        [[(builtin addInteger)
                                                          [[(builtin addInteger) [[(builtin multiplyInteger) ocxs4] ocxs4]] [[(builtin multiplyInteger) ocys4] ocys4]]] [[(builtin multiplyInteger) oczs4] oczs4]]] (con integer 2175625)]]])]))
                                            [[(builtin quotientInteger)
                                              [[(builtin addInteger)
                                                [[(builtin addInteger) [[(builtin multiplyInteger) ocxs4] dx]] [[(builtin multiplyInteger) ocys4] dy]]] [[(builtin multiplyInteger) oczs4] dz]]] (con integer 4096)]])
                                          [[(builtin subtractInteger) oz] (con integer -7168)]])
                                        [[(builtin subtractInteger) oy] (con integer 1475)]])
                                      [[(builtin subtractInteger) ox] (con integer 3482)]]])
                                    [(lam ocxs3
                                      [(lam ocys3
                                        [(lam oczs3
                                          [(lam bs3
                                            (force [[[(force (builtin ifThenElse))
                                                [[(builtin lessThanEqualsInteger) (con integer 0)] bs3]] (delay (con integer 100000000))]
                                                (delay
                                                  [(lam discs3
                                                    (force [[[(force (builtin ifThenElse))
                                                        [[(builtin lessThanEqualsInteger) discs3] (con integer 0)]] (delay (con integer 100000000))]
                                                        (delay
                                                          [(lam hts3
                                                            (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 48)] hts3]] (delay hts3)] (delay (con integer 100000000))]))
                                                          [[(builtin subtractInteger) [[(builtin subtractInteger) (con integer 0)] bs3]] [isqrt discs3]]])]))
                                                  [[(builtin subtractInteger) [[(builtin multiplyInteger) bs3] bs3]]
                                                    [[(builtin subtractInteger)
                                                      [[(builtin addInteger)
                                                        [[(builtin addInteger) [[(builtin multiplyInteger) ocxs3] ocxs3]] [[(builtin multiplyInteger) ocys3] ocys3]]] [[(builtin multiplyInteger) oczs3] oczs3]]] (con integer 2958400)]]])]))
                                          [[(builtin quotientInteger)
                                            [[(builtin addInteger)
                                              [[(builtin addInteger) [[(builtin multiplyInteger) ocxs3] dx]] [[(builtin multiplyInteger) ocys3] dy]]] [[(builtin multiplyInteger) oczs3] dz]]] (con integer 4096)]])
                                        [[(builtin subtractInteger) oz] (con integer -6758)]])
                                      [[(builtin subtractInteger) oy] (con integer 1720)]])
                                    [[(builtin subtractInteger) ox] (con integer -2130)]]])
                                  [(lam ocxs2
                                    [(lam ocys2
                                      [(lam oczs2
                                        [(lam bs2
                                          (force [[[(force (builtin ifThenElse))
                                              [[(builtin lessThanEqualsInteger) (con integer 0)] bs2]] (delay (con integer 100000000))]
                                              (delay
                                                [(lam discs2
                                                  (force [[[(force (builtin ifThenElse))
                                                      [[(builtin lessThanEqualsInteger) discs2] (con integer 0)]] (delay (con integer 100000000))]
                                                      (delay
                                                        [(lam hts2
                                                          (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 48)] hts2]] (delay hts2)] (delay (con integer 100000000))]))
                                                        [[(builtin subtractInteger) [[(builtin subtractInteger) (con integer 0)] bs2]] [isqrt discs2]]])]))
                                                [[(builtin subtractInteger) [[(builtin multiplyInteger) bs2] bs2]]
                                                  [[(builtin subtractInteger)
                                                    [[(builtin addInteger)
                                                      [[(builtin addInteger) [[(builtin multiplyInteger) ocxs2] ocxs2]] [[(builtin multiplyInteger) ocys2] ocys2]]] [[(builtin multiplyInteger) oczs2] oczs2]]] (con integer 8219689)]]])]))
                                        [[(builtin quotientInteger)
                                          [[(builtin addInteger)
                                            [[(builtin addInteger) [[(builtin multiplyInteger) ocxs2] dx]] [[(builtin multiplyInteger) ocys2] dy]]] [[(builtin multiplyInteger) oczs2] dz]]] (con integer 4096)]])
                                      [[(builtin subtractInteger) oz] (con integer -819)]])
                                    [[(builtin subtractInteger) oy] (con integer 2867)]])
                                  [[(builtin subtractInteger) ox] (con integer 7168)]]])
                                [(lam ocxs1
                                  [(lam ocys1
                                    [(lam oczs1
                                      [(lam bs1
                                        (force [[[(force (builtin ifThenElse))
                                            [[(builtin lessThanEqualsInteger) (con integer 0)] bs1]] (delay (con integer 100000000))]
                                            (delay
                                              [(lam discs1
                                                (force [[[(force (builtin ifThenElse))
                                                    [[(builtin lessThanEqualsInteger) discs1] (con integer 0)]] (delay (con integer 100000000))]
                                                    (delay
                                                      [(lam hts1
                                                        (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 48)] hts1]] (delay hts1)] (delay (con integer 100000000))]))
                                                      [[(builtin subtractInteger) [[(builtin subtractInteger) (con integer 0)] bs1]] [isqrt discs1]]])]))
                                              [[(builtin subtractInteger) [[(builtin multiplyInteger) bs1] bs1]]
                                                [[(builtin subtractInteger)
                                                  [[(builtin addInteger)
                                                    [[(builtin addInteger) [[(builtin multiplyInteger) ocxs1] ocxs1]] [[(builtin multiplyInteger) ocys1] ocys1]]] [[(builtin multiplyInteger) oczs1] oczs1]]] (con integer 9437184)]]])]))
                                      [[(builtin quotientInteger)
                                        [[(builtin addInteger)
                                          [[(builtin addInteger) [[(builtin multiplyInteger) ocxs1] dx]] [[(builtin multiplyInteger) ocys1] dy]]] [[(builtin multiplyInteger) oczs1] dz]]] (con integer 4096)]])
                                    [[(builtin subtractInteger) oz] (con integer -1434)]])
                                  [[(builtin subtractInteger) oy] (con integer 3072)]])
                                [[(builtin subtractInteger) ox] (con integer -7578)]]])
                              [(lam ocxs0
                                [(lam ocys0
                                  [(lam oczs0
                                    [(lam bs0
                                      (force [[[(force (builtin ifThenElse))
                                          [[(builtin lessThanEqualsInteger) (con integer 0)] bs0]] (delay (con integer 100000000))]
                                          (delay
                                            [(lam discs0
                                              (force [[[(force (builtin ifThenElse))
                                                  [[(builtin lessThanEqualsInteger) discs0] (con integer 0)]] (delay (con integer 100000000))]
                                                  (delay
                                                    [(lam hts0
                                                      (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 48)] hts0]] (delay hts0)] (delay (con integer 100000000))]))
                                                    [[(builtin subtractInteger) [[(builtin subtractInteger) (con integer 0)] bs0]] [isqrt discs0]]])]))
                                            [[(builtin subtractInteger) [[(builtin multiplyInteger) bs0] bs0]]
                                              [[(builtin subtractInteger)
                                                [[(builtin addInteger)
                                                  [[(builtin addInteger) [[(builtin multiplyInteger) ocxs0] ocxs0]] [[(builtin multiplyInteger) ocys0] ocys0]]] [[(builtin multiplyInteger) oczs0] oczs0]]] (con integer 18498601)]]])]))
                                    [[(builtin quotientInteger)
                                      [[(builtin addInteger)
                                        [[(builtin addInteger) [[(builtin multiplyInteger) ocxs0] dx]] [[(builtin multiplyInteger) ocys0] dy]]] [[(builtin multiplyInteger) oczs0] dz]]] (con integer 4096)]])
                                  [[(builtin subtractInteger) oz] (con integer 1638)]])
                                [[(builtin subtractInteger) oy] (con integer 4301)]])
                              [[(builtin subtractInteger) ox] (con integer 0)]]]))))))))]])
          (lam traceSelf
            (lam ox
              (lam oy
                (lam oz
                  (lam dx
                    (lam dy
                      (lam dz
                        (lam depth
                          (lam ht
                            (lam hid
                              (lam nx
                                (lam ny
                                  (lam nz
                                    (lam baseAlb
                                      (lam refl
                                        [(lam px
                                          [(lam py
                                            [(lam pz
                                              [(lam alb
                                                [(lam ar
                                                  [(lam ag
                                                    [(lam ab
                                                      [(lam shad
                                                        [(lam ndotl
                                                          [(lam diff
                                                            [(lam ambW
                                                              [(lam litFactor
                                                                [(lam dDotN
                                                                  [(lam rxRaw
                                                                    [(lam ryRaw
                                                                      [(lam rzRaw
                                                                        [(lam rLen
                                                                          [(lam rx
                                                                            [(lam ry
                                                                              [(lam rz
                                                                                [(lam specDot
                                                                                  [(lam sp2
                                                                                    [(lam sp4
                                                                                      [(lam sp8
                                                                                        [(lam sp16
                                                                                          [(lam sp32
                                                                                            [(lam specAdd
                                                                                              [(lam locR
                                                                                                [(lam locG
                                                                                                  [(lam locB
                                                                                                    [(lam localPacked
                                                                                                      [(lam omv
                                                                                                        [(lam omv3
                                                                                                          [(lam fres
                                                                                                            [(lam shaded
                                                                                                              (force [[[(force (builtin ifThenElse))
                                                                                                                  [[(builtin lessThanEqualsInteger) ht] (con integer 32768)]] (delay shaded)]
                                                                                                                  (delay
                                                                                                                    [(lam skyBg
                                                                                                                      [(lam fogW
                                                                                                                        [(lam w1
                                                                                                                          [(lam r1
                                                                                                                            [(lam g1
                                                                                                                              [(lam b1
                                                                                                                                [(lam r2
                                                                                                                                  [(lam g2
                                                                                                                                    [(lam b2
                                                                                                                                      [(lam rb
                                                                                                                                        [(lam gb
                                                                                                                                          [(lam bb
                                                                                                                                            [[(builtin addInteger) [[(builtin multiplyInteger) rb] (con integer 65536)]]
                                                                                                                                              [[(builtin addInteger) [[(builtin multiplyInteger) gb] (con integer 256)]] bb]])
                                                                                                                                          [(lam bbt
                                                                                                                                            (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) bbt] (con integer 0)]] (delay (con integer 0))]
                                                                                                                                                (delay
                                                                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 255)] bbt]] (delay (con integer 255))] (delay bbt)]))]))
                                                                                                                                          [[(builtin quotientInteger)
                                                                                                                                            [[(builtin addInteger) [[(builtin multiplyInteger) w1] b1]] [[(builtin multiplyInteger) fogW] b2]]] (con integer 4096)]]])
                                                                                                                                        [(lam bgt
                                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) bgt] (con integer 0)]] (delay (con integer 0))]
                                                                                                                                              (delay
                                                                                                                                                (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 255)] bgt]] (delay (con integer 255))] (delay bgt)]))]))
                                                                                                                                        [[(builtin quotientInteger)
                                                                                                                                          [[(builtin addInteger) [[(builtin multiplyInteger) w1] g1]] [[(builtin multiplyInteger) fogW] g2]]] (con integer 4096)]]])
                                                                                                                                      [(lam brt
                                                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) brt] (con integer 0)]] (delay (con integer 0))]
                                                                                                                                            (delay
                                                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 255)] brt]] (delay (con integer 255))] (delay brt)]))]))
                                                                                                                                      [[(builtin quotientInteger)
                                                                                                                                        [[(builtin addInteger) [[(builtin multiplyInteger) w1] r1]] [[(builtin multiplyInteger) fogW] r2]]] (con integer 4096)]]])
                                                                                                                                    [[(builtin subtractInteger) skyBg]
                                                                                                                                      [[(builtin multiplyInteger) [[(builtin quotientInteger) skyBg] (con integer 256)]] (con integer 256)]]])
                                                                                                                                  [[(builtin subtractInteger) [[(builtin quotientInteger) skyBg] (con integer 256)]]
                                                                                                                                    [[(builtin multiplyInteger)
                                                                                                                                      [[(builtin quotientInteger) skyBg] (con integer 65536)]] (con integer 256)]]])
                                                                                                                                [[(builtin quotientInteger) skyBg] (con integer 65536)]])
                                                                                                                              [[(builtin subtractInteger) shaded]
                                                                                                                                [[(builtin multiplyInteger) [[(builtin quotientInteger) shaded] (con integer 256)]] (con integer 256)]]])
                                                                                                                            [[(builtin subtractInteger) [[(builtin quotientInteger) shaded] (con integer 256)]]
                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                [[(builtin quotientInteger) shaded] (con integer 65536)]] (con integer 256)]]])
                                                                                                                          [[(builtin quotientInteger) shaded] (con integer 65536)]])
                                                                                                                        [[(builtin subtractInteger) (con integer 4096)] fogW]])
                                                                                                                      [(lam fw
                                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) fw] (con integer 0)]] (delay (con integer 0))]
                                                                                                                            (delay
                                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 4096)] fw]] (delay (con integer 4096))] (delay fw)]))]))
                                                                                                                      [[(builtin quotientInteger) [[(builtin subtractInteger) ht] (con integer 32768)]] (con integer 28)]]])
                                                                                                                    [[[sky dx] dy] dz]])]))
                                                                                                            (force [[[(force (builtin ifThenElse))
                                                                                                                (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] depth]]
                                                                                                                    (delay [[(builtin lessThanInteger) (con integer 0)] fres])] (delay (con bool False))])]
                                                                                                                (delay
                                                                                                                  [(lam reflCol
                                                                                                                    [(lam w1
                                                                                                                      [(lam r1
                                                                                                                        [(lam g1
                                                                                                                          [(lam b1
                                                                                                                            [(lam r2
                                                                                                                              [(lam g2
                                                                                                                                [(lam b2
                                                                                                                                  [(lam rb
                                                                                                                                    [(lam gb
                                                                                                                                      [(lam bb
                                                                                                                                        [[(builtin addInteger) [[(builtin multiplyInteger) rb] (con integer 65536)]]
                                                                                                                                          [[(builtin addInteger) [[(builtin multiplyInteger) gb] (con integer 256)]] bb]])
                                                                                                                                      [(lam bbt
                                                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) bbt] (con integer 0)]] (delay (con integer 0))]
                                                                                                                                            (delay
                                                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 255)] bbt]] (delay (con integer 255))] (delay bbt)]))]))
                                                                                                                                      [[(builtin quotientInteger)
                                                                                                                                        [[(builtin addInteger) [[(builtin multiplyInteger) w1] b1]] [[(builtin multiplyInteger) fres] b2]]] (con integer 4096)]]])
                                                                                                                                    [(lam bgt
                                                                                                                                      (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) bgt] (con integer 0)]] (delay (con integer 0))]
                                                                                                                                          (delay
                                                                                                                                            (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 255)] bgt]] (delay (con integer 255))] (delay bgt)]))]))
                                                                                                                                    [[(builtin quotientInteger)
                                                                                                                                      [[(builtin addInteger) [[(builtin multiplyInteger) w1] g1]] [[(builtin multiplyInteger) fres] g2]]] (con integer 4096)]]])
                                                                                                                                  [(lam brt
                                                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) brt] (con integer 0)]] (delay (con integer 0))]
                                                                                                                                        (delay
                                                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 255)] brt]] (delay (con integer 255))] (delay brt)]))]))
                                                                                                                                  [[(builtin quotientInteger)
                                                                                                                                    [[(builtin addInteger) [[(builtin multiplyInteger) w1] r1]] [[(builtin multiplyInteger) fres] r2]]] (con integer 4096)]]])
                                                                                                                                [[(builtin subtractInteger) reflCol]
                                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                                    [[(builtin quotientInteger) reflCol] (con integer 256)]] (con integer 256)]]])
                                                                                                                              [[(builtin subtractInteger)
                                                                                                                                [[(builtin quotientInteger) reflCol] (con integer 256)]]
                                                                                                                                [[(builtin multiplyInteger)
                                                                                                                                  [[(builtin quotientInteger) reflCol] (con integer 65536)]] (con integer 256)]]])
                                                                                                                            [[(builtin quotientInteger) reflCol] (con integer 65536)]])
                                                                                                                          [[(builtin subtractInteger) localPacked]
                                                                                                                            [[(builtin multiplyInteger)
                                                                                                                              [[(builtin quotientInteger) localPacked] (con integer 256)]] (con integer 256)]]])
                                                                                                                        [[(builtin subtractInteger)
                                                                                                                          [[(builtin quotientInteger) localPacked] (con integer 256)]]
                                                                                                                          [[(builtin multiplyInteger)
                                                                                                                            [[(builtin quotientInteger) localPacked] (con integer 65536)]] (con integer 256)]]])
                                                                                                                      [[(builtin quotientInteger) localPacked] (con integer 65536)]])
                                                                                                                    [[(builtin subtractInteger) (con integer 4096)] fres]])
                                                                                                                  [[[[[[[traceSelf
                                                                                                                    [[(builtin addInteger) px]
                                                                                                                      [[(builtin quotientInteger) [[(builtin multiplyInteger) nx] (con integer 24)]] (con integer 4096)]]]
                                                                                                                    [[(builtin addInteger) py]
                                                                                                                      [[(builtin quotientInteger) [[(builtin multiplyInteger) ny] (con integer 24)]] (con integer 4096)]]]
                                                                                                                    [[(builtin addInteger) pz]
                                                                                                                      [[(builtin quotientInteger) [[(builtin multiplyInteger) nz] (con integer 24)]] (con integer 4096)]]] rx] ry] rz] [[(builtin subtractInteger) depth] (con integer 1)]]])] (delay localPacked)])])
                                                                                                          [[(builtin addInteger) refl]
                                                                                                            [[(builtin quotientInteger)
                                                                                                              [[(builtin multiplyInteger) [[(builtin subtractInteger) (con integer 4096)] refl]] omv3]] (con integer 4096)]]])
                                                                                                        [[(builtin quotientInteger)
                                                                                                          [[(builtin multiplyInteger)
                                                                                                            [[(builtin quotientInteger) [[(builtin multiplyInteger) omv] omv]] (con integer 4096)]] omv]] (con integer 4096)]])
                                                                                                      [(lam fomv
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) fomv] (con integer 0)]] (delay (con integer 0))]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 4096)] fomv]] (delay (con integer 4096))] (delay fomv)]))]))
                                                                                                      [[(builtin addInteger) (con integer 4096)] dDotN]]])
                                                                                                    [[(builtin addInteger) [[(builtin multiplyInteger) locR] (con integer 65536)]]
                                                                                                      [[(builtin addInteger) [[(builtin multiplyInteger) locG] (con integer 256)]] locB]]])
                                                                                                  [(lam lb
                                                                                                    (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) lb] (con integer 0)]] (delay (con integer 0))]
                                                                                                        (delay
                                                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 255)] lb]] (delay (con integer 255))] (delay lb)]))]))
                                                                                                  [[(builtin addInteger)
                                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) ab] litFactor]] (con integer 4096)]]
                                                                                                    [[(builtin quotientInteger)
                                                                                                      [[(builtin multiplyInteger) specAdd] (con integer 225)]] (con integer 255)]]]])
                                                                                                [(lam lg
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) lg] (con integer 0)]] (delay (con integer 0))]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 255)] lg]] (delay (con integer 255))] (delay lg)]))]))
                                                                                                [[(builtin addInteger)
                                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) ag] litFactor]] (con integer 4096)]]
                                                                                                  [[(builtin quotientInteger)
                                                                                                    [[(builtin multiplyInteger) specAdd] (con integer 245)]] (con integer 255)]]]])
                                                                                              [(lam lr
                                                                                                (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) lr] (con integer 0)]] (delay (con integer 0))]
                                                                                                    (delay
                                                                                                      (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 255)] lr]] (delay (con integer 255))] (delay lr)]))]))
                                                                                              [[(builtin addInteger)
                                                                                                [[(builtin quotientInteger) [[(builtin multiplyInteger) ar] litFactor]] (con integer 4096)]] specAdd]]])
                                                                                            [[(builtin quotientInteger) [[(builtin multiplyInteger) sp32] (con integer 230)]] (con integer 4096)]])
                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) sp16] sp16]] (con integer 4096)]])
                                                                                        [[(builtin quotientInteger) [[(builtin multiplyInteger) sp8] sp8]] (con integer 4096)]])
                                                                                      [[(builtin quotientInteger) [[(builtin multiplyInteger) sp4] sp4]] (con integer 4096)]])
                                                                                    [[(builtin quotientInteger) [[(builtin multiplyInteger) sp2] sp2]] (con integer 4096)]])
                                                                                  [[(builtin quotientInteger) [[(builtin multiplyInteger) specDot] specDot]] (con integer 4096)]])
                                                                                (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) shad] (con integer 0)]]
                                                                                    (delay
                                                                                      [(lam sdl
                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) sdl] (con integer 0)]] (delay (con integer 0))]
                                                                                            (delay
                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 4096)] sdl]] (delay (con integer 4096))] (delay sdl)]))]))
                                                                                      [[(builtin quotientInteger)
                                                                                        [[(builtin addInteger)
                                                                                          [[(builtin addInteger) [[(builtin multiplyInteger) rx] (con integer -2364)]] [[(builtin multiplyInteger) ry] (con integer 2834)]]] [[(builtin multiplyInteger) rz] (con integer -1773)]]] (con integer 4096)]])] (delay (con integer 0))])])
                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) rzRaw] (con integer 4096)]] rLen]])
                                                                            [[(builtin quotientInteger) [[(builtin multiplyInteger) ryRaw] (con integer 4096)]] rLen]])
                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) rxRaw] (con integer 4096)]] rLen]])
                                                                        [(lam rl2
                                                                          [(lam rlv
                                                                            (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] rlv]] (delay rlv)] (delay (con integer 4096))]))
                                                                          [isqrt rl2]])
                                                                        [[(builtin addInteger)
                                                                          [[(builtin addInteger) [[(builtin multiplyInteger) rxRaw] rxRaw]] [[(builtin multiplyInteger) ryRaw] ryRaw]]] [[(builtin multiplyInteger) rzRaw] rzRaw]]]])
                                                                      [[(builtin subtractInteger) dz]
                                                                        [[(builtin quotientInteger)
                                                                          [[(builtin multiplyInteger) (con integer 2)] [[(builtin multiplyInteger) dDotN] nz]]] (con integer 4096)]]])
                                                                    [[(builtin subtractInteger) dy]
                                                                      [[(builtin quotientInteger)
                                                                        [[(builtin multiplyInteger) (con integer 2)] [[(builtin multiplyInteger) dDotN] ny]]] (con integer 4096)]]])
                                                                  [[(builtin subtractInteger) dx]
                                                                    [[(builtin quotientInteger)
                                                                      [[(builtin multiplyInteger) (con integer 2)] [[(builtin multiplyInteger) dDotN] nx]]] (con integer 4096)]]])
                                                                [[(builtin quotientInteger)
                                                                  [[(builtin addInteger)
                                                                    [[(builtin addInteger) [[(builtin multiplyInteger) dx] nx]] [[(builtin multiplyInteger) dy] ny]]] [[(builtin multiplyInteger) dz] nz]]] (con integer 4096)]])
                                                              [[(builtin addInteger) ambW]
                                                                [[(builtin quotientInteger) [[(builtin multiplyInteger) diff] (con integer 3450)]] (con integer 4096)]]])
                                                            [[(builtin addInteger) (con integer 950)]
                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) ny] (con integer 420)]] (con integer 4096)]]])
                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) shad] (con integer 0)]] (delay ndotl)] (delay (con integer 0))])])
                                                        [(lam ndl
                                                          (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) ndl] (con integer 0)]] (delay (con integer 0))]
                                                              (delay
                                                                (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 4096)] ndl]] (delay (con integer 4096))] (delay ndl)]))]))
                                                        [[(builtin quotientInteger)
                                                          [[(builtin addInteger)
                                                            [[(builtin addInteger) [[(builtin multiplyInteger) nx] (con integer -2364)]] [[(builtin multiplyInteger) ny] (con integer 2834)]]] [[(builtin multiplyInteger) nz] (con integer -1773)]]] (con integer 4096)]]])
                                                      [[[inShadow
                                                        [[(builtin addInteger) px]
                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) nx] (con integer 24)]] (con integer 4096)]]]
                                                        [[(builtin addInteger) py]
                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) ny] (con integer 24)]] (con integer 4096)]]]
                                                        [[(builtin addInteger) pz]
                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) nz] (con integer 24)]] (con integer 4096)]]]])
                                                    [[(builtin subtractInteger) alb]
                                                      [[(builtin multiplyInteger) [[(builtin quotientInteger) alb] (con integer 256)]] (con integer 256)]]])
                                                  [[(builtin subtractInteger) [[(builtin quotientInteger) alb] (con integer 256)]]
                                                    [[(builtin multiplyInteger) [[(builtin quotientInteger) alb] (con integer 65536)]] (con integer 256)]]])
                                                [[(builtin quotientInteger) alb] (con integer 65536)]])
                                              (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) hid] (con integer 5)]] (delay baseAlb)]
                                                  (delay
                                                    [(lam tx
                                                      [(lam tz
                                                        [(lam parity
                                                          (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) parity] (con integer 0)]] (delay (con integer 1712174))] (delay (con integer 15262422))]))
                                                        [[(builtin subtractInteger) [[(builtin addInteger) tx] tz]]
                                                          [[(builtin multiplyInteger)
                                                            [[(builtin quotientInteger) [[(builtin addInteger) tx] tz]] (con integer 2)]] (con integer 2)]]])
                                                      [[(builtin quotientInteger) [[(builtin addInteger) pz] (con integer 307200)]] (con integer 3072)]])
                                                    [[(builtin quotientInteger) [[(builtin addInteger) px] (con integer 307200)]] (con integer 3072)]])])])
                                            [[(builtin addInteger) oz]
                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) ht] dz]] (con integer 4096)]]])
                                          [[(builtin addInteger) oy]
                                            [[(builtin quotientInteger) [[(builtin multiplyInteger) ht] dy]] (con integer 4096)]]])
                                        [[(builtin addInteger) ox]
                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) ht] dx]] (con integer 4096)]]])))))))))))))))])
        (lam shx
          (lam shy
            (lam shz
              [(lam sxh0
                [(lam syh0
                  [(lam szh0
                    [(lam sbh0
                      (force [[[(force (builtin ifThenElse))
                          [[(builtin lessThanEqualsInteger) (con integer 0)] sbh0]]
                          (delay
                            [(lam sxh1
                              [(lam syh1
                                [(lam szh1
                                  [(lam sbh1
                                    (force [[[(force (builtin ifThenElse))
                                        [[(builtin lessThanEqualsInteger) (con integer 0)] sbh1]]
                                        (delay
                                          [(lam sxh2
                                            [(lam syh2
                                              [(lam szh2
                                                [(lam sbh2
                                                  (force [[[(force (builtin ifThenElse))
                                                      [[(builtin lessThanEqualsInteger) (con integer 0)] sbh2]]
                                                      (delay
                                                        [(lam sxh3
                                                          [(lam syh3
                                                            [(lam szh3
                                                              [(lam sbh3
                                                                (force [[[(force (builtin ifThenElse))
                                                                    [[(builtin lessThanEqualsInteger) (con integer 0)] sbh3]]
                                                                    (delay
                                                                      [(lam sxh4
                                                                        [(lam syh4
                                                                          [(lam szh4
                                                                            [(lam sbh4
                                                                              (force [[[(force (builtin ifThenElse))
                                                                                  [[(builtin lessThanEqualsInteger) (con integer 0)] sbh4]] (delay (con integer 0))]
                                                                                  (delay
                                                                                    [(lam sdh4
                                                                                      (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] sdh4]] (delay (con integer 1))] (delay (con integer 0))]))
                                                                                    [[(builtin subtractInteger) [[(builtin multiplyInteger) sbh4] sbh4]]
                                                                                      [[(builtin subtractInteger)
                                                                                        [[(builtin addInteger)
                                                                                          [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] sxh4]] [[(builtin multiplyInteger) syh4] syh4]]] [[(builtin multiplyInteger) szh4] szh4]]] (con integer 2175625)]]])]))
                                                                            [[(builtin quotientInteger)
                                                                              [[(builtin addInteger)
                                                                                [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] (con integer -2364)]] [[(builtin multiplyInteger) syh4] (con integer 2834)]]] [[(builtin multiplyInteger) szh4] (con integer -1773)]]] (con integer 4096)]])
                                                                          [[(builtin subtractInteger) shz] (con integer -7168)]])
                                                                        [[(builtin subtractInteger) shy] (con integer 1475)]])
                                                                      [[(builtin subtractInteger) shx] (con integer 3482)]])]
                                                                    (delay
                                                                      [(lam sdh3
                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] sdh3]] (delay (con integer 1))]
                                                                            (delay
                                                                              [(lam sxh4
                                                                                [(lam syh4
                                                                                  [(lam szh4
                                                                                    [(lam sbh4
                                                                                      (force [[[(force (builtin ifThenElse))
                                                                                          [[(builtin lessThanEqualsInteger) (con integer 0)] sbh4]] (delay (con integer 0))]
                                                                                          (delay
                                                                                            [(lam sdh4
                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] sdh4]] (delay (con integer 1))] (delay (con integer 0))]))
                                                                                            [[(builtin subtractInteger) [[(builtin multiplyInteger) sbh4] sbh4]]
                                                                                              [[(builtin subtractInteger)
                                                                                                [[(builtin addInteger)
                                                                                                  [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] sxh4]] [[(builtin multiplyInteger) syh4] syh4]]] [[(builtin multiplyInteger) szh4] szh4]]] (con integer 2175625)]]])]))
                                                                                    [[(builtin quotientInteger)
                                                                                      [[(builtin addInteger)
                                                                                        [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] (con integer -2364)]] [[(builtin multiplyInteger) syh4] (con integer 2834)]]] [[(builtin multiplyInteger) szh4] (con integer -1773)]]] (con integer 4096)]])
                                                                                  [[(builtin subtractInteger) shz] (con integer -7168)]])
                                                                                [[(builtin subtractInteger) shy] (con integer 1475)]])
                                                                              [[(builtin subtractInteger) shx] (con integer 3482)]])]))
                                                                      [[(builtin subtractInteger) [[(builtin multiplyInteger) sbh3] sbh3]]
                                                                        [[(builtin subtractInteger)
                                                                          [[(builtin addInteger)
                                                                            [[(builtin addInteger) [[(builtin multiplyInteger) sxh3] sxh3]] [[(builtin multiplyInteger) syh3] syh3]]] [[(builtin multiplyInteger) szh3] szh3]]] (con integer 2958400)]]])]))
                                                              [[(builtin quotientInteger)
                                                                [[(builtin addInteger)
                                                                  [[(builtin addInteger) [[(builtin multiplyInteger) sxh3] (con integer -2364)]] [[(builtin multiplyInteger) syh3] (con integer 2834)]]] [[(builtin multiplyInteger) szh3] (con integer -1773)]]] (con integer 4096)]])
                                                            [[(builtin subtractInteger) shz] (con integer -6758)]])
                                                          [[(builtin subtractInteger) shy] (con integer 1720)]])
                                                        [[(builtin subtractInteger) shx] (con integer -2130)]])]
                                                      (delay
                                                        [(lam sdh2
                                                          (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] sdh2]] (delay (con integer 1))]
                                                              (delay
                                                                [(lam sxh3
                                                                  [(lam syh3
                                                                    [(lam szh3
                                                                      [(lam sbh3
                                                                        (force [[[(force (builtin ifThenElse))
                                                                            [[(builtin lessThanEqualsInteger) (con integer 0)] sbh3]]
                                                                            (delay
                                                                              [(lam sxh4
                                                                                [(lam syh4
                                                                                  [(lam szh4
                                                                                    [(lam sbh4
                                                                                      (force [[[(force (builtin ifThenElse))
                                                                                          [[(builtin lessThanEqualsInteger) (con integer 0)] sbh4]] (delay (con integer 0))]
                                                                                          (delay
                                                                                            [(lam sdh4
                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] sdh4]] (delay (con integer 1))] (delay (con integer 0))]))
                                                                                            [[(builtin subtractInteger) [[(builtin multiplyInteger) sbh4] sbh4]]
                                                                                              [[(builtin subtractInteger)
                                                                                                [[(builtin addInteger)
                                                                                                  [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] sxh4]] [[(builtin multiplyInteger) syh4] syh4]]] [[(builtin multiplyInteger) szh4] szh4]]] (con integer 2175625)]]])]))
                                                                                    [[(builtin quotientInteger)
                                                                                      [[(builtin addInteger)
                                                                                        [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] (con integer -2364)]] [[(builtin multiplyInteger) syh4] (con integer 2834)]]] [[(builtin multiplyInteger) szh4] (con integer -1773)]]] (con integer 4096)]])
                                                                                  [[(builtin subtractInteger) shz] (con integer -7168)]])
                                                                                [[(builtin subtractInteger) shy] (con integer 1475)]])
                                                                              [[(builtin subtractInteger) shx] (con integer 3482)]])]
                                                                            (delay
                                                                              [(lam sdh3
                                                                                (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] sdh3]] (delay (con integer 1))]
                                                                                    (delay
                                                                                      [(lam sxh4
                                                                                        [(lam syh4
                                                                                          [(lam szh4
                                                                                            [(lam sbh4
                                                                                              (force [[[(force (builtin ifThenElse))
                                                                                                  [[(builtin lessThanEqualsInteger) (con integer 0)] sbh4]] (delay (con integer 0))]
                                                                                                  (delay
                                                                                                    [(lam sdh4
                                                                                                      (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] sdh4]] (delay (con integer 1))] (delay (con integer 0))]))
                                                                                                    [[(builtin subtractInteger) [[(builtin multiplyInteger) sbh4] sbh4]]
                                                                                                      [[(builtin subtractInteger)
                                                                                                        [[(builtin addInteger)
                                                                                                          [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] sxh4]] [[(builtin multiplyInteger) syh4] syh4]]] [[(builtin multiplyInteger) szh4] szh4]]] (con integer 2175625)]]])]))
                                                                                            [[(builtin quotientInteger)
                                                                                              [[(builtin addInteger)
                                                                                                [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] (con integer -2364)]] [[(builtin multiplyInteger) syh4] (con integer 2834)]]] [[(builtin multiplyInteger) szh4] (con integer -1773)]]] (con integer 4096)]])
                                                                                          [[(builtin subtractInteger) shz] (con integer -7168)]])
                                                                                        [[(builtin subtractInteger) shy] (con integer 1475)]])
                                                                                      [[(builtin subtractInteger) shx] (con integer 3482)]])]))
                                                                              [[(builtin subtractInteger) [[(builtin multiplyInteger) sbh3] sbh3]]
                                                                                [[(builtin subtractInteger)
                                                                                  [[(builtin addInteger)
                                                                                    [[(builtin addInteger) [[(builtin multiplyInteger) sxh3] sxh3]] [[(builtin multiplyInteger) syh3] syh3]]] [[(builtin multiplyInteger) szh3] szh3]]] (con integer 2958400)]]])]))
                                                                      [[(builtin quotientInteger)
                                                                        [[(builtin addInteger)
                                                                          [[(builtin addInteger) [[(builtin multiplyInteger) sxh3] (con integer -2364)]] [[(builtin multiplyInteger) syh3] (con integer 2834)]]] [[(builtin multiplyInteger) szh3] (con integer -1773)]]] (con integer 4096)]])
                                                                    [[(builtin subtractInteger) shz] (con integer -6758)]])
                                                                  [[(builtin subtractInteger) shy] (con integer 1720)]])
                                                                [[(builtin subtractInteger) shx] (con integer -2130)]])]))
                                                        [[(builtin subtractInteger) [[(builtin multiplyInteger) sbh2] sbh2]]
                                                          [[(builtin subtractInteger)
                                                            [[(builtin addInteger)
                                                              [[(builtin addInteger) [[(builtin multiplyInteger) sxh2] sxh2]] [[(builtin multiplyInteger) syh2] syh2]]] [[(builtin multiplyInteger) szh2] szh2]]] (con integer 8219689)]]])]))
                                                [[(builtin quotientInteger)
                                                  [[(builtin addInteger)
                                                    [[(builtin addInteger) [[(builtin multiplyInteger) sxh2] (con integer -2364)]] [[(builtin multiplyInteger) syh2] (con integer 2834)]]] [[(builtin multiplyInteger) szh2] (con integer -1773)]]] (con integer 4096)]])
                                              [[(builtin subtractInteger) shz] (con integer -819)]])
                                            [[(builtin subtractInteger) shy] (con integer 2867)]])
                                          [[(builtin subtractInteger) shx] (con integer 7168)]])]
                                        (delay
                                          [(lam sdh1
                                            (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] sdh1]] (delay (con integer 1))]
                                                (delay
                                                  [(lam sxh2
                                                    [(lam syh2
                                                      [(lam szh2
                                                        [(lam sbh2
                                                          (force [[[(force (builtin ifThenElse))
                                                              [[(builtin lessThanEqualsInteger) (con integer 0)] sbh2]]
                                                              (delay
                                                                [(lam sxh3
                                                                  [(lam syh3
                                                                    [(lam szh3
                                                                      [(lam sbh3
                                                                        (force [[[(force (builtin ifThenElse))
                                                                            [[(builtin lessThanEqualsInteger) (con integer 0)] sbh3]]
                                                                            (delay
                                                                              [(lam sxh4
                                                                                [(lam syh4
                                                                                  [(lam szh4
                                                                                    [(lam sbh4
                                                                                      (force [[[(force (builtin ifThenElse))
                                                                                          [[(builtin lessThanEqualsInteger) (con integer 0)] sbh4]] (delay (con integer 0))]
                                                                                          (delay
                                                                                            [(lam sdh4
                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] sdh4]] (delay (con integer 1))] (delay (con integer 0))]))
                                                                                            [[(builtin subtractInteger) [[(builtin multiplyInteger) sbh4] sbh4]]
                                                                                              [[(builtin subtractInteger)
                                                                                                [[(builtin addInteger)
                                                                                                  [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] sxh4]] [[(builtin multiplyInteger) syh4] syh4]]] [[(builtin multiplyInteger) szh4] szh4]]] (con integer 2175625)]]])]))
                                                                                    [[(builtin quotientInteger)
                                                                                      [[(builtin addInteger)
                                                                                        [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] (con integer -2364)]] [[(builtin multiplyInteger) syh4] (con integer 2834)]]] [[(builtin multiplyInteger) szh4] (con integer -1773)]]] (con integer 4096)]])
                                                                                  [[(builtin subtractInteger) shz] (con integer -7168)]])
                                                                                [[(builtin subtractInteger) shy] (con integer 1475)]])
                                                                              [[(builtin subtractInteger) shx] (con integer 3482)]])]
                                                                            (delay
                                                                              [(lam sdh3
                                                                                (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] sdh3]] (delay (con integer 1))]
                                                                                    (delay
                                                                                      [(lam sxh4
                                                                                        [(lam syh4
                                                                                          [(lam szh4
                                                                                            [(lam sbh4
                                                                                              (force [[[(force (builtin ifThenElse))
                                                                                                  [[(builtin lessThanEqualsInteger) (con integer 0)] sbh4]] (delay (con integer 0))]
                                                                                                  (delay
                                                                                                    [(lam sdh4
                                                                                                      (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] sdh4]] (delay (con integer 1))] (delay (con integer 0))]))
                                                                                                    [[(builtin subtractInteger) [[(builtin multiplyInteger) sbh4] sbh4]]
                                                                                                      [[(builtin subtractInteger)
                                                                                                        [[(builtin addInteger)
                                                                                                          [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] sxh4]] [[(builtin multiplyInteger) syh4] syh4]]] [[(builtin multiplyInteger) szh4] szh4]]] (con integer 2175625)]]])]))
                                                                                            [[(builtin quotientInteger)
                                                                                              [[(builtin addInteger)
                                                                                                [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] (con integer -2364)]] [[(builtin multiplyInteger) syh4] (con integer 2834)]]] [[(builtin multiplyInteger) szh4] (con integer -1773)]]] (con integer 4096)]])
                                                                                          [[(builtin subtractInteger) shz] (con integer -7168)]])
                                                                                        [[(builtin subtractInteger) shy] (con integer 1475)]])
                                                                                      [[(builtin subtractInteger) shx] (con integer 3482)]])]))
                                                                              [[(builtin subtractInteger) [[(builtin multiplyInteger) sbh3] sbh3]]
                                                                                [[(builtin subtractInteger)
                                                                                  [[(builtin addInteger)
                                                                                    [[(builtin addInteger) [[(builtin multiplyInteger) sxh3] sxh3]] [[(builtin multiplyInteger) syh3] syh3]]] [[(builtin multiplyInteger) szh3] szh3]]] (con integer 2958400)]]])]))
                                                                      [[(builtin quotientInteger)
                                                                        [[(builtin addInteger)
                                                                          [[(builtin addInteger) [[(builtin multiplyInteger) sxh3] (con integer -2364)]] [[(builtin multiplyInteger) syh3] (con integer 2834)]]] [[(builtin multiplyInteger) szh3] (con integer -1773)]]] (con integer 4096)]])
                                                                    [[(builtin subtractInteger) shz] (con integer -6758)]])
                                                                  [[(builtin subtractInteger) shy] (con integer 1720)]])
                                                                [[(builtin subtractInteger) shx] (con integer -2130)]])]
                                                              (delay
                                                                [(lam sdh2
                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] sdh2]] (delay (con integer 1))]
                                                                      (delay
                                                                        [(lam sxh3
                                                                          [(lam syh3
                                                                            [(lam szh3
                                                                              [(lam sbh3
                                                                                (force [[[(force (builtin ifThenElse))
                                                                                    [[(builtin lessThanEqualsInteger) (con integer 0)] sbh3]]
                                                                                    (delay
                                                                                      [(lam sxh4
                                                                                        [(lam syh4
                                                                                          [(lam szh4
                                                                                            [(lam sbh4
                                                                                              (force [[[(force (builtin ifThenElse))
                                                                                                  [[(builtin lessThanEqualsInteger) (con integer 0)] sbh4]] (delay (con integer 0))]
                                                                                                  (delay
                                                                                                    [(lam sdh4
                                                                                                      (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] sdh4]] (delay (con integer 1))] (delay (con integer 0))]))
                                                                                                    [[(builtin subtractInteger) [[(builtin multiplyInteger) sbh4] sbh4]]
                                                                                                      [[(builtin subtractInteger)
                                                                                                        [[(builtin addInteger)
                                                                                                          [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] sxh4]] [[(builtin multiplyInteger) syh4] syh4]]] [[(builtin multiplyInteger) szh4] szh4]]] (con integer 2175625)]]])]))
                                                                                            [[(builtin quotientInteger)
                                                                                              [[(builtin addInteger)
                                                                                                [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] (con integer -2364)]] [[(builtin multiplyInteger) syh4] (con integer 2834)]]] [[(builtin multiplyInteger) szh4] (con integer -1773)]]] (con integer 4096)]])
                                                                                          [[(builtin subtractInteger) shz] (con integer -7168)]])
                                                                                        [[(builtin subtractInteger) shy] (con integer 1475)]])
                                                                                      [[(builtin subtractInteger) shx] (con integer 3482)]])]
                                                                                    (delay
                                                                                      [(lam sdh3
                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] sdh3]] (delay (con integer 1))]
                                                                                            (delay
                                                                                              [(lam sxh4
                                                                                                [(lam syh4
                                                                                                  [(lam szh4
                                                                                                    [(lam sbh4
                                                                                                      (force [[[(force (builtin ifThenElse))
                                                                                                          [[(builtin lessThanEqualsInteger) (con integer 0)] sbh4]] (delay (con integer 0))]
                                                                                                          (delay
                                                                                                            [(lam sdh4
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] sdh4]] (delay (con integer 1))] (delay (con integer 0))]))
                                                                                                            [[(builtin subtractInteger) [[(builtin multiplyInteger) sbh4] sbh4]]
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger)
                                                                                                                  [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] sxh4]] [[(builtin multiplyInteger) syh4] syh4]]] [[(builtin multiplyInteger) szh4] szh4]]] (con integer 2175625)]]])]))
                                                                                                    [[(builtin quotientInteger)
                                                                                                      [[(builtin addInteger)
                                                                                                        [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] (con integer -2364)]] [[(builtin multiplyInteger) syh4] (con integer 2834)]]] [[(builtin multiplyInteger) szh4] (con integer -1773)]]] (con integer 4096)]])
                                                                                                  [[(builtin subtractInteger) shz] (con integer -7168)]])
                                                                                                [[(builtin subtractInteger) shy] (con integer 1475)]])
                                                                                              [[(builtin subtractInteger) shx] (con integer 3482)]])]))
                                                                                      [[(builtin subtractInteger) [[(builtin multiplyInteger) sbh3] sbh3]]
                                                                                        [[(builtin subtractInteger)
                                                                                          [[(builtin addInteger)
                                                                                            [[(builtin addInteger) [[(builtin multiplyInteger) sxh3] sxh3]] [[(builtin multiplyInteger) syh3] syh3]]] [[(builtin multiplyInteger) szh3] szh3]]] (con integer 2958400)]]])]))
                                                                              [[(builtin quotientInteger)
                                                                                [[(builtin addInteger)
                                                                                  [[(builtin addInteger) [[(builtin multiplyInteger) sxh3] (con integer -2364)]] [[(builtin multiplyInteger) syh3] (con integer 2834)]]] [[(builtin multiplyInteger) szh3] (con integer -1773)]]] (con integer 4096)]])
                                                                            [[(builtin subtractInteger) shz] (con integer -6758)]])
                                                                          [[(builtin subtractInteger) shy] (con integer 1720)]])
                                                                        [[(builtin subtractInteger) shx] (con integer -2130)]])]))
                                                                [[(builtin subtractInteger) [[(builtin multiplyInteger) sbh2] sbh2]]
                                                                  [[(builtin subtractInteger)
                                                                    [[(builtin addInteger)
                                                                      [[(builtin addInteger) [[(builtin multiplyInteger) sxh2] sxh2]] [[(builtin multiplyInteger) syh2] syh2]]] [[(builtin multiplyInteger) szh2] szh2]]] (con integer 8219689)]]])]))
                                                        [[(builtin quotientInteger)
                                                          [[(builtin addInteger)
                                                            [[(builtin addInteger) [[(builtin multiplyInteger) sxh2] (con integer -2364)]] [[(builtin multiplyInteger) syh2] (con integer 2834)]]] [[(builtin multiplyInteger) szh2] (con integer -1773)]]] (con integer 4096)]])
                                                      [[(builtin subtractInteger) shz] (con integer -819)]])
                                                    [[(builtin subtractInteger) shy] (con integer 2867)]])
                                                  [[(builtin subtractInteger) shx] (con integer 7168)]])]))
                                          [[(builtin subtractInteger) [[(builtin multiplyInteger) sbh1] sbh1]]
                                            [[(builtin subtractInteger)
                                              [[(builtin addInteger)
                                                [[(builtin addInteger) [[(builtin multiplyInteger) sxh1] sxh1]] [[(builtin multiplyInteger) syh1] syh1]]] [[(builtin multiplyInteger) szh1] szh1]]] (con integer 9437184)]]])]))
                                  [[(builtin quotientInteger)
                                    [[(builtin addInteger)
                                      [[(builtin addInteger) [[(builtin multiplyInteger) sxh1] (con integer -2364)]] [[(builtin multiplyInteger) syh1] (con integer 2834)]]] [[(builtin multiplyInteger) szh1] (con integer -1773)]]] (con integer 4096)]])
                                [[(builtin subtractInteger) shz] (con integer -1434)]])
                              [[(builtin subtractInteger) shy] (con integer 3072)]])
                            [[(builtin subtractInteger) shx] (con integer -7578)]])]
                          (delay
                            [(lam sdh0
                              (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] sdh0]] (delay (con integer 1))]
                                  (delay
                                    [(lam sxh1
                                      [(lam syh1
                                        [(lam szh1
                                          [(lam sbh1
                                            (force [[[(force (builtin ifThenElse))
                                                [[(builtin lessThanEqualsInteger) (con integer 0)] sbh1]]
                                                (delay
                                                  [(lam sxh2
                                                    [(lam syh2
                                                      [(lam szh2
                                                        [(lam sbh2
                                                          (force [[[(force (builtin ifThenElse))
                                                              [[(builtin lessThanEqualsInteger) (con integer 0)] sbh2]]
                                                              (delay
                                                                [(lam sxh3
                                                                  [(lam syh3
                                                                    [(lam szh3
                                                                      [(lam sbh3
                                                                        (force [[[(force (builtin ifThenElse))
                                                                            [[(builtin lessThanEqualsInteger) (con integer 0)] sbh3]]
                                                                            (delay
                                                                              [(lam sxh4
                                                                                [(lam syh4
                                                                                  [(lam szh4
                                                                                    [(lam sbh4
                                                                                      (force [[[(force (builtin ifThenElse))
                                                                                          [[(builtin lessThanEqualsInteger) (con integer 0)] sbh4]] (delay (con integer 0))]
                                                                                          (delay
                                                                                            [(lam sdh4
                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] sdh4]] (delay (con integer 1))] (delay (con integer 0))]))
                                                                                            [[(builtin subtractInteger) [[(builtin multiplyInteger) sbh4] sbh4]]
                                                                                              [[(builtin subtractInteger)
                                                                                                [[(builtin addInteger)
                                                                                                  [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] sxh4]] [[(builtin multiplyInteger) syh4] syh4]]] [[(builtin multiplyInteger) szh4] szh4]]] (con integer 2175625)]]])]))
                                                                                    [[(builtin quotientInteger)
                                                                                      [[(builtin addInteger)
                                                                                        [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] (con integer -2364)]] [[(builtin multiplyInteger) syh4] (con integer 2834)]]] [[(builtin multiplyInteger) szh4] (con integer -1773)]]] (con integer 4096)]])
                                                                                  [[(builtin subtractInteger) shz] (con integer -7168)]])
                                                                                [[(builtin subtractInteger) shy] (con integer 1475)]])
                                                                              [[(builtin subtractInteger) shx] (con integer 3482)]])]
                                                                            (delay
                                                                              [(lam sdh3
                                                                                (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] sdh3]] (delay (con integer 1))]
                                                                                    (delay
                                                                                      [(lam sxh4
                                                                                        [(lam syh4
                                                                                          [(lam szh4
                                                                                            [(lam sbh4
                                                                                              (force [[[(force (builtin ifThenElse))
                                                                                                  [[(builtin lessThanEqualsInteger) (con integer 0)] sbh4]] (delay (con integer 0))]
                                                                                                  (delay
                                                                                                    [(lam sdh4
                                                                                                      (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] sdh4]] (delay (con integer 1))] (delay (con integer 0))]))
                                                                                                    [[(builtin subtractInteger) [[(builtin multiplyInteger) sbh4] sbh4]]
                                                                                                      [[(builtin subtractInteger)
                                                                                                        [[(builtin addInteger)
                                                                                                          [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] sxh4]] [[(builtin multiplyInteger) syh4] syh4]]] [[(builtin multiplyInteger) szh4] szh4]]] (con integer 2175625)]]])]))
                                                                                            [[(builtin quotientInteger)
                                                                                              [[(builtin addInteger)
                                                                                                [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] (con integer -2364)]] [[(builtin multiplyInteger) syh4] (con integer 2834)]]] [[(builtin multiplyInteger) szh4] (con integer -1773)]]] (con integer 4096)]])
                                                                                          [[(builtin subtractInteger) shz] (con integer -7168)]])
                                                                                        [[(builtin subtractInteger) shy] (con integer 1475)]])
                                                                                      [[(builtin subtractInteger) shx] (con integer 3482)]])]))
                                                                              [[(builtin subtractInteger) [[(builtin multiplyInteger) sbh3] sbh3]]
                                                                                [[(builtin subtractInteger)
                                                                                  [[(builtin addInteger)
                                                                                    [[(builtin addInteger) [[(builtin multiplyInteger) sxh3] sxh3]] [[(builtin multiplyInteger) syh3] syh3]]] [[(builtin multiplyInteger) szh3] szh3]]] (con integer 2958400)]]])]))
                                                                      [[(builtin quotientInteger)
                                                                        [[(builtin addInteger)
                                                                          [[(builtin addInteger) [[(builtin multiplyInteger) sxh3] (con integer -2364)]] [[(builtin multiplyInteger) syh3] (con integer 2834)]]] [[(builtin multiplyInteger) szh3] (con integer -1773)]]] (con integer 4096)]])
                                                                    [[(builtin subtractInteger) shz] (con integer -6758)]])
                                                                  [[(builtin subtractInteger) shy] (con integer 1720)]])
                                                                [[(builtin subtractInteger) shx] (con integer -2130)]])]
                                                              (delay
                                                                [(lam sdh2
                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] sdh2]] (delay (con integer 1))]
                                                                      (delay
                                                                        [(lam sxh3
                                                                          [(lam syh3
                                                                            [(lam szh3
                                                                              [(lam sbh3
                                                                                (force [[[(force (builtin ifThenElse))
                                                                                    [[(builtin lessThanEqualsInteger) (con integer 0)] sbh3]]
                                                                                    (delay
                                                                                      [(lam sxh4
                                                                                        [(lam syh4
                                                                                          [(lam szh4
                                                                                            [(lam sbh4
                                                                                              (force [[[(force (builtin ifThenElse))
                                                                                                  [[(builtin lessThanEqualsInteger) (con integer 0)] sbh4]] (delay (con integer 0))]
                                                                                                  (delay
                                                                                                    [(lam sdh4
                                                                                                      (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] sdh4]] (delay (con integer 1))] (delay (con integer 0))]))
                                                                                                    [[(builtin subtractInteger) [[(builtin multiplyInteger) sbh4] sbh4]]
                                                                                                      [[(builtin subtractInteger)
                                                                                                        [[(builtin addInteger)
                                                                                                          [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] sxh4]] [[(builtin multiplyInteger) syh4] syh4]]] [[(builtin multiplyInteger) szh4] szh4]]] (con integer 2175625)]]])]))
                                                                                            [[(builtin quotientInteger)
                                                                                              [[(builtin addInteger)
                                                                                                [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] (con integer -2364)]] [[(builtin multiplyInteger) syh4] (con integer 2834)]]] [[(builtin multiplyInteger) szh4] (con integer -1773)]]] (con integer 4096)]])
                                                                                          [[(builtin subtractInteger) shz] (con integer -7168)]])
                                                                                        [[(builtin subtractInteger) shy] (con integer 1475)]])
                                                                                      [[(builtin subtractInteger) shx] (con integer 3482)]])]
                                                                                    (delay
                                                                                      [(lam sdh3
                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] sdh3]] (delay (con integer 1))]
                                                                                            (delay
                                                                                              [(lam sxh4
                                                                                                [(lam syh4
                                                                                                  [(lam szh4
                                                                                                    [(lam sbh4
                                                                                                      (force [[[(force (builtin ifThenElse))
                                                                                                          [[(builtin lessThanEqualsInteger) (con integer 0)] sbh4]] (delay (con integer 0))]
                                                                                                          (delay
                                                                                                            [(lam sdh4
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] sdh4]] (delay (con integer 1))] (delay (con integer 0))]))
                                                                                                            [[(builtin subtractInteger) [[(builtin multiplyInteger) sbh4] sbh4]]
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger)
                                                                                                                  [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] sxh4]] [[(builtin multiplyInteger) syh4] syh4]]] [[(builtin multiplyInteger) szh4] szh4]]] (con integer 2175625)]]])]))
                                                                                                    [[(builtin quotientInteger)
                                                                                                      [[(builtin addInteger)
                                                                                                        [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] (con integer -2364)]] [[(builtin multiplyInteger) syh4] (con integer 2834)]]] [[(builtin multiplyInteger) szh4] (con integer -1773)]]] (con integer 4096)]])
                                                                                                  [[(builtin subtractInteger) shz] (con integer -7168)]])
                                                                                                [[(builtin subtractInteger) shy] (con integer 1475)]])
                                                                                              [[(builtin subtractInteger) shx] (con integer 3482)]])]))
                                                                                      [[(builtin subtractInteger) [[(builtin multiplyInteger) sbh3] sbh3]]
                                                                                        [[(builtin subtractInteger)
                                                                                          [[(builtin addInteger)
                                                                                            [[(builtin addInteger) [[(builtin multiplyInteger) sxh3] sxh3]] [[(builtin multiplyInteger) syh3] syh3]]] [[(builtin multiplyInteger) szh3] szh3]]] (con integer 2958400)]]])]))
                                                                              [[(builtin quotientInteger)
                                                                                [[(builtin addInteger)
                                                                                  [[(builtin addInteger) [[(builtin multiplyInteger) sxh3] (con integer -2364)]] [[(builtin multiplyInteger) syh3] (con integer 2834)]]] [[(builtin multiplyInteger) szh3] (con integer -1773)]]] (con integer 4096)]])
                                                                            [[(builtin subtractInteger) shz] (con integer -6758)]])
                                                                          [[(builtin subtractInteger) shy] (con integer 1720)]])
                                                                        [[(builtin subtractInteger) shx] (con integer -2130)]])]))
                                                                [[(builtin subtractInteger) [[(builtin multiplyInteger) sbh2] sbh2]]
                                                                  [[(builtin subtractInteger)
                                                                    [[(builtin addInteger)
                                                                      [[(builtin addInteger) [[(builtin multiplyInteger) sxh2] sxh2]] [[(builtin multiplyInteger) syh2] syh2]]] [[(builtin multiplyInteger) szh2] szh2]]] (con integer 8219689)]]])]))
                                                        [[(builtin quotientInteger)
                                                          [[(builtin addInteger)
                                                            [[(builtin addInteger) [[(builtin multiplyInteger) sxh2] (con integer -2364)]] [[(builtin multiplyInteger) syh2] (con integer 2834)]]] [[(builtin multiplyInteger) szh2] (con integer -1773)]]] (con integer 4096)]])
                                                      [[(builtin subtractInteger) shz] (con integer -819)]])
                                                    [[(builtin subtractInteger) shy] (con integer 2867)]])
                                                  [[(builtin subtractInteger) shx] (con integer 7168)]])]
                                                (delay
                                                  [(lam sdh1
                                                    (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] sdh1]] (delay (con integer 1))]
                                                        (delay
                                                          [(lam sxh2
                                                            [(lam syh2
                                                              [(lam szh2
                                                                [(lam sbh2
                                                                  (force [[[(force (builtin ifThenElse))
                                                                      [[(builtin lessThanEqualsInteger) (con integer 0)] sbh2]]
                                                                      (delay
                                                                        [(lam sxh3
                                                                          [(lam syh3
                                                                            [(lam szh3
                                                                              [(lam sbh3
                                                                                (force [[[(force (builtin ifThenElse))
                                                                                    [[(builtin lessThanEqualsInteger) (con integer 0)] sbh3]]
                                                                                    (delay
                                                                                      [(lam sxh4
                                                                                        [(lam syh4
                                                                                          [(lam szh4
                                                                                            [(lam sbh4
                                                                                              (force [[[(force (builtin ifThenElse))
                                                                                                  [[(builtin lessThanEqualsInteger) (con integer 0)] sbh4]] (delay (con integer 0))]
                                                                                                  (delay
                                                                                                    [(lam sdh4
                                                                                                      (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] sdh4]] (delay (con integer 1))] (delay (con integer 0))]))
                                                                                                    [[(builtin subtractInteger) [[(builtin multiplyInteger) sbh4] sbh4]]
                                                                                                      [[(builtin subtractInteger)
                                                                                                        [[(builtin addInteger)
                                                                                                          [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] sxh4]] [[(builtin multiplyInteger) syh4] syh4]]] [[(builtin multiplyInteger) szh4] szh4]]] (con integer 2175625)]]])]))
                                                                                            [[(builtin quotientInteger)
                                                                                              [[(builtin addInteger)
                                                                                                [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] (con integer -2364)]] [[(builtin multiplyInteger) syh4] (con integer 2834)]]] [[(builtin multiplyInteger) szh4] (con integer -1773)]]] (con integer 4096)]])
                                                                                          [[(builtin subtractInteger) shz] (con integer -7168)]])
                                                                                        [[(builtin subtractInteger) shy] (con integer 1475)]])
                                                                                      [[(builtin subtractInteger) shx] (con integer 3482)]])]
                                                                                    (delay
                                                                                      [(lam sdh3
                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] sdh3]] (delay (con integer 1))]
                                                                                            (delay
                                                                                              [(lam sxh4
                                                                                                [(lam syh4
                                                                                                  [(lam szh4
                                                                                                    [(lam sbh4
                                                                                                      (force [[[(force (builtin ifThenElse))
                                                                                                          [[(builtin lessThanEqualsInteger) (con integer 0)] sbh4]] (delay (con integer 0))]
                                                                                                          (delay
                                                                                                            [(lam sdh4
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] sdh4]] (delay (con integer 1))] (delay (con integer 0))]))
                                                                                                            [[(builtin subtractInteger) [[(builtin multiplyInteger) sbh4] sbh4]]
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger)
                                                                                                                  [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] sxh4]] [[(builtin multiplyInteger) syh4] syh4]]] [[(builtin multiplyInteger) szh4] szh4]]] (con integer 2175625)]]])]))
                                                                                                    [[(builtin quotientInteger)
                                                                                                      [[(builtin addInteger)
                                                                                                        [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] (con integer -2364)]] [[(builtin multiplyInteger) syh4] (con integer 2834)]]] [[(builtin multiplyInteger) szh4] (con integer -1773)]]] (con integer 4096)]])
                                                                                                  [[(builtin subtractInteger) shz] (con integer -7168)]])
                                                                                                [[(builtin subtractInteger) shy] (con integer 1475)]])
                                                                                              [[(builtin subtractInteger) shx] (con integer 3482)]])]))
                                                                                      [[(builtin subtractInteger) [[(builtin multiplyInteger) sbh3] sbh3]]
                                                                                        [[(builtin subtractInteger)
                                                                                          [[(builtin addInteger)
                                                                                            [[(builtin addInteger) [[(builtin multiplyInteger) sxh3] sxh3]] [[(builtin multiplyInteger) syh3] syh3]]] [[(builtin multiplyInteger) szh3] szh3]]] (con integer 2958400)]]])]))
                                                                              [[(builtin quotientInteger)
                                                                                [[(builtin addInteger)
                                                                                  [[(builtin addInteger) [[(builtin multiplyInteger) sxh3] (con integer -2364)]] [[(builtin multiplyInteger) syh3] (con integer 2834)]]] [[(builtin multiplyInteger) szh3] (con integer -1773)]]] (con integer 4096)]])
                                                                            [[(builtin subtractInteger) shz] (con integer -6758)]])
                                                                          [[(builtin subtractInteger) shy] (con integer 1720)]])
                                                                        [[(builtin subtractInteger) shx] (con integer -2130)]])]
                                                                      (delay
                                                                        [(lam sdh2
                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] sdh2]] (delay (con integer 1))]
                                                                              (delay
                                                                                [(lam sxh3
                                                                                  [(lam syh3
                                                                                    [(lam szh3
                                                                                      [(lam sbh3
                                                                                        (force [[[(force (builtin ifThenElse))
                                                                                            [[(builtin lessThanEqualsInteger) (con integer 0)] sbh3]]
                                                                                            (delay
                                                                                              [(lam sxh4
                                                                                                [(lam syh4
                                                                                                  [(lam szh4
                                                                                                    [(lam sbh4
                                                                                                      (force [[[(force (builtin ifThenElse))
                                                                                                          [[(builtin lessThanEqualsInteger) (con integer 0)] sbh4]] (delay (con integer 0))]
                                                                                                          (delay
                                                                                                            [(lam sdh4
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] sdh4]] (delay (con integer 1))] (delay (con integer 0))]))
                                                                                                            [[(builtin subtractInteger) [[(builtin multiplyInteger) sbh4] sbh4]]
                                                                                                              [[(builtin subtractInteger)
                                                                                                                [[(builtin addInteger)
                                                                                                                  [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] sxh4]] [[(builtin multiplyInteger) syh4] syh4]]] [[(builtin multiplyInteger) szh4] szh4]]] (con integer 2175625)]]])]))
                                                                                                    [[(builtin quotientInteger)
                                                                                                      [[(builtin addInteger)
                                                                                                        [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] (con integer -2364)]] [[(builtin multiplyInteger) syh4] (con integer 2834)]]] [[(builtin multiplyInteger) szh4] (con integer -1773)]]] (con integer 4096)]])
                                                                                                  [[(builtin subtractInteger) shz] (con integer -7168)]])
                                                                                                [[(builtin subtractInteger) shy] (con integer 1475)]])
                                                                                              [[(builtin subtractInteger) shx] (con integer 3482)]])]
                                                                                            (delay
                                                                                              [(lam sdh3
                                                                                                (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] sdh3]] (delay (con integer 1))]
                                                                                                    (delay
                                                                                                      [(lam sxh4
                                                                                                        [(lam syh4
                                                                                                          [(lam szh4
                                                                                                            [(lam sbh4
                                                                                                              (force [[[(force (builtin ifThenElse))
                                                                                                                  [[(builtin lessThanEqualsInteger) (con integer 0)] sbh4]] (delay (con integer 0))]
                                                                                                                  (delay
                                                                                                                    [(lam sdh4
                                                                                                                      (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 0)] sdh4]] (delay (con integer 1))] (delay (con integer 0))]))
                                                                                                                    [[(builtin subtractInteger) [[(builtin multiplyInteger) sbh4] sbh4]]
                                                                                                                      [[(builtin subtractInteger)
                                                                                                                        [[(builtin addInteger)
                                                                                                                          [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] sxh4]] [[(builtin multiplyInteger) syh4] syh4]]] [[(builtin multiplyInteger) szh4] szh4]]] (con integer 2175625)]]])]))
                                                                                                            [[(builtin quotientInteger)
                                                                                                              [[(builtin addInteger)
                                                                                                                [[(builtin addInteger) [[(builtin multiplyInteger) sxh4] (con integer -2364)]] [[(builtin multiplyInteger) syh4] (con integer 2834)]]] [[(builtin multiplyInteger) szh4] (con integer -1773)]]] (con integer 4096)]])
                                                                                                          [[(builtin subtractInteger) shz] (con integer -7168)]])
                                                                                                        [[(builtin subtractInteger) shy] (con integer 1475)]])
                                                                                                      [[(builtin subtractInteger) shx] (con integer 3482)]])]))
                                                                                              [[(builtin subtractInteger) [[(builtin multiplyInteger) sbh3] sbh3]]
                                                                                                [[(builtin subtractInteger)
                                                                                                  [[(builtin addInteger)
                                                                                                    [[(builtin addInteger) [[(builtin multiplyInteger) sxh3] sxh3]] [[(builtin multiplyInteger) syh3] syh3]]] [[(builtin multiplyInteger) szh3] szh3]]] (con integer 2958400)]]])]))
                                                                                      [[(builtin quotientInteger)
                                                                                        [[(builtin addInteger)
                                                                                          [[(builtin addInteger) [[(builtin multiplyInteger) sxh3] (con integer -2364)]] [[(builtin multiplyInteger) syh3] (con integer 2834)]]] [[(builtin multiplyInteger) szh3] (con integer -1773)]]] (con integer 4096)]])
                                                                                    [[(builtin subtractInteger) shz] (con integer -6758)]])
                                                                                  [[(builtin subtractInteger) shy] (con integer 1720)]])
                                                                                [[(builtin subtractInteger) shx] (con integer -2130)]])]))
                                                                        [[(builtin subtractInteger) [[(builtin multiplyInteger) sbh2] sbh2]]
                                                                          [[(builtin subtractInteger)
                                                                            [[(builtin addInteger)
                                                                              [[(builtin addInteger) [[(builtin multiplyInteger) sxh2] sxh2]] [[(builtin multiplyInteger) syh2] syh2]]] [[(builtin multiplyInteger) szh2] szh2]]] (con integer 8219689)]]])]))
                                                                [[(builtin quotientInteger)
                                                                  [[(builtin addInteger)
                                                                    [[(builtin addInteger) [[(builtin multiplyInteger) sxh2] (con integer -2364)]] [[(builtin multiplyInteger) syh2] (con integer 2834)]]] [[(builtin multiplyInteger) szh2] (con integer -1773)]]] (con integer 4096)]])
                                                              [[(builtin subtractInteger) shz] (con integer -819)]])
                                                            [[(builtin subtractInteger) shy] (con integer 2867)]])
                                                          [[(builtin subtractInteger) shx] (con integer 7168)]])]))
                                                  [[(builtin subtractInteger) [[(builtin multiplyInteger) sbh1] sbh1]]
                                                    [[(builtin subtractInteger)
                                                      [[(builtin addInteger)
                                                        [[(builtin addInteger) [[(builtin multiplyInteger) sxh1] sxh1]] [[(builtin multiplyInteger) syh1] syh1]]] [[(builtin multiplyInteger) szh1] szh1]]] (con integer 9437184)]]])]))
                                          [[(builtin quotientInteger)
                                            [[(builtin addInteger)
                                              [[(builtin addInteger) [[(builtin multiplyInteger) sxh1] (con integer -2364)]] [[(builtin multiplyInteger) syh1] (con integer 2834)]]] [[(builtin multiplyInteger) szh1] (con integer -1773)]]] (con integer 4096)]])
                                        [[(builtin subtractInteger) shz] (con integer -1434)]])
                                      [[(builtin subtractInteger) shy] (con integer 3072)]])
                                    [[(builtin subtractInteger) shx] (con integer -7578)]])]))
                            [[(builtin subtractInteger) [[(builtin multiplyInteger) sbh0] sbh0]]
                              [[(builtin subtractInteger)
                                [[(builtin addInteger)
                                  [[(builtin addInteger) [[(builtin multiplyInteger) sxh0] sxh0]] [[(builtin multiplyInteger) syh0] syh0]]] [[(builtin multiplyInteger) szh0] szh0]]] (con integer 18498601)]]])]))
                    [[(builtin quotientInteger)
                      [[(builtin addInteger)
                        [[(builtin addInteger) [[(builtin multiplyInteger) sxh0] (con integer -2364)]] [[(builtin multiplyInteger) syh0] (con integer 2834)]]] [[(builtin multiplyInteger) szh0] (con integer -1773)]]] (con integer 4096)]])
                  [[(builtin subtractInteger) shz] (con integer 1638)]])
                [[(builtin subtractInteger) shy] (con integer 4301)]])
              [[(builtin subtractInteger) shx] (con integer 0)]])))])
      (lam dx
        (lam dy
          (lam dz
            [(lam sdot
              [(lam tSky
                [(lam omSky
                  [(lam baseR
                    [(lam baseG
                      [(lam baseB
                        [(lam sunGlow
                          [(lam skyR
                            [(lam skyG
                              [(lam skyB
                                [[(builtin addInteger) [[(builtin multiplyInteger) skyR] (con integer 65536)]]
                                  [[(builtin addInteger) [[(builtin multiplyInteger) skyG] (con integer 256)]] skyB]])
                              [(lam sb
                                (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) sb] (con integer 0)]] (delay (con integer 0))]
                                    (delay
                                      (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 255)] sb]] (delay (con integer 255))] (delay sb)]))]))
                              [[(builtin addInteger) baseB]
                                [[(builtin quotientInteger) [[(builtin multiplyInteger) sunGlow] (con integer 6)]] (con integer 10)]]]])
                            [(lam sg
                              (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) sg] (con integer 0)]] (delay (con integer 0))]
                                  (delay
                                    (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 255)] sg]] (delay (con integer 255))] (delay sg)]))]))
                            [[(builtin addInteger) baseG]
                              [[(builtin quotientInteger) [[(builtin multiplyInteger) sunGlow] (con integer 9)]] (con integer 10)]]]])
                          [(lam sr
                            (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) sr] (con integer 0)]] (delay (con integer 0))]
                                (delay
                                  (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 255)] sr]] (delay (con integer 255))] (delay sr)]))]))
                          [[(builtin addInteger) baseR] sunGlow]]])
                        (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) sdot] (con integer 3200)]] (delay (con integer 0))]
                            (delay
                              [(lam sg1
                                [(lam halo
                                  (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 4060)] sdot]]
                                      (delay [[(builtin addInteger) halo] (con integer 140)])] (delay halo)]))
                                [[(builtin quotientInteger) [[(builtin multiplyInteger) sg1] sg1]] (con integer 6400)]])
                              [[(builtin subtractInteger) sdot] (con integer 3200)]])])])
                      [[(builtin quotientInteger)
                        [[(builtin addInteger) [[(builtin multiplyInteger) omSky] (con integer 148)]] [[(builtin multiplyInteger) tSky] (con integer 148)]]] (con integer 4096)]])
                    [[(builtin quotientInteger)
                      [[(builtin addInteger) [[(builtin multiplyInteger) omSky] (con integer 186)]] [[(builtin multiplyInteger) tSky] (con integer 62)]]] (con integer 4096)]])
                  [[(builtin quotientInteger)
                    [[(builtin addInteger) [[(builtin multiplyInteger) omSky] (con integer 242)]] [[(builtin multiplyInteger) tSky] (con integer 24)]]] (con integer 4096)]])
                [[(builtin subtractInteger) (con integer 4096)] tSky]])
              [(lam ts
                (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) ts] (con integer 0)]] (delay (con integer 0))]
                    (delay
                      (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 4096)] ts]] (delay (con integer 4096))] (delay ts)]))]))
              [[(builtin quotientInteger)
                [[(builtin multiplyInteger) [[(builtin addInteger) dy] (con integer 200)]] (con integer 4096)]] (con integer 4096)]]])
            [[(builtin quotientInteger)
              [[(builtin addInteger)
                [[(builtin addInteger) [[(builtin multiplyInteger) dx] (con integer -2364)]] [[(builtin multiplyInteger) dy] (con integer 2834)]]] [[(builtin multiplyInteger) dz] (con integer -1773)]]] (con integer 4096)]])))])
    (lam qn
      (force [[[(force (builtin ifThenElse)) [[(builtin lessThanEqualsInteger) qn] (con integer 0)]] (delay (con integer 0))]
          (delay
            [(lam g0
              [[[z
                (lam sqL
                  (lam sx
                    (lam sprev
                      [(lam nx
                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) nx] sx]] (delay nx)]
                            (delay
                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) nx] sprev]]
                                  (delay
                                    (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) nx] sx]] (delay nx)] (delay sx)]))] (delay [[sqL nx] sx])]))]))
                      [[(builtin quotientInteger)
                        [[(builtin addInteger) sx] [[(builtin quotientInteger) qn] sx]]] (con integer 2)]])))] g0] (con integer -1)])
            (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) qn] (con integer 16384)]] (delay (con integer 128))]
                (delay
                  (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) qn] (con integer 262144)]] (delay (con integer 512))]
                      (delay
                        (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) qn] (con integer 4194304)]] (delay (con integer 2048))]
                            (delay
                              (force [[[(force (builtin ifThenElse))
                                  [[(builtin lessThanInteger) qn] (con integer 67108864)]] (delay (con integer 8192))]
                                  (delay
                                    (force [[[(force (builtin ifThenElse))
                                        [[(builtin lessThanInteger) qn] (con integer 1073741824)]] (delay (con integer 32768))] (delay (con integer 131072))]))]))]))]))])])]))])
  (lam f [(lam x [f (lam v [[x x] v])]) (lam x [f (lam v [[x x] v])])])]
)
