(program 1.1.0
  [(lam z
    [(lam r2
      [(lam inner
        [(lam q1
          [(builtin addInteger)
           [(builtin multiplyInteger) (con integer 4) q1]
           (con integer 16001)])
         [[[z (lam self_x (lam x (lam acc
           (force [(force (builtin ifThenElse))
             [(builtin equalsInteger) x (con integer 0)]
             (delay acc)
             (delay [[self_x [(builtin subtractInteger) x (con integer 1)]]
                     [[[inner [(builtin multiplyInteger) x x]] (con integer 4000)] acc]])]))))]
          (con integer 4000)]
          (con integer 0)]])
       [z (lam self_y (lam x2 (lam y (lam acc
         (force [(force (builtin ifThenElse))
           [(builtin equalsInteger) y (con integer 0)]
           (delay acc)
           (delay [[[self_y x2] [(builtin subtractInteger) y (con integer 1)]]
                   (force [(force (builtin ifThenElse))
                     [(builtin lessThanEqualsInteger)
                      [(builtin addInteger) x2 [(builtin multiplyInteger) y y]]
                      r2]
                     (delay [(builtin addInteger) acc (con integer 1)])
                     (delay acc)])])])))))]])
     (con integer 16000000)])
   (lam f [(lam x [f (lam v [[x x] v])]) (lam x [f (lam v [[x x] v])])])])
